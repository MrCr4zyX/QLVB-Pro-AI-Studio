use crate::desktop_pin::{is_autostart_enabled, set_autostart_enabled};
use crate::model::{format_iso, today_iso, today_local_date};
use crate::reminders::{
    format_date_input_from_iso, generate_reminder_id, load_reminders, next_occurrence_date,
    parse_date_input, parse_time_input, save_reminders, ReminderCalType, ReminderItem,
    ReminderRepeat,
};
use crate::sync::{decode_quick_bundle, is_valid_apps_script_url, resolve_data_dir, WidgetConfig};
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush,
    DeleteDC, DeleteObject, EndPaint, ExtTextOutW, GetDC, GetTextExtentPoint32W, InvalidateRect,
    ReleaseDC, SelectObject, SetBkColor, SetBkMode, SetTextColor, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HBRUSH, HDC, HFONT, PAINTSTRUCT, SRCCOPY,
};
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipAddPathArc, GdipClosePathFigure, GdipCreateBitmapFromScan0, GdipCreateFont,
    GdipCreateFontFamilyFromName, GdipCreatePath, GdipCreatePen1, GdipCreateSolidFill,
    GdipCreateStringFormat, GdipDeleteBrush, GdipDeleteFont, GdipDeleteFontFamily,
    GdipDeleteGraphics, GdipDeletePath, GdipDeletePen, GdipDeleteStringFormat, GdipDisposeImage,
    GdipDrawLine, GdipDrawPath, GdipDrawString, GdipFillPath, GdipGetImageGraphicsContext,
    GdipSetSmoothingMode, GdipSetStringFormatAlign, GdipSetStringFormatFlags,
    GdipSetStringFormatLineAlign, GdipSetStringFormatTrimming, GdipSetTextRenderingHint, GpBitmap,
    GpBrush, GpFont, GpFontFamily, GpGraphics, GpImage, GpPath, GpPen, GpSolidFill, GpStringFormat,
    RectF,
};
use windows_sys::Win32::Foundation::SIZE;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, GetSystemMetrics, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, LoadCursorW, LoadIconW, PostMessageW, RegisterClassW,
    SendMessageW, SetForegroundWindow, SetWindowPos, SetWindowTextW, ShowWindow, ES_AUTOHSCROLL,
    ES_MULTILINE, ES_PASSWORD, IDC_ARROW, SM_CXSCREEN, SM_CYSCREEN, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SW_HIDE, SW_SHOW, WM_APP, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_SETFONT, WNDCLASSW, WS_CHILD, WS_CLIPCHILDREN,
    WS_POPUP, WS_TABSTOP, WS_VISIBLE,
};

pub const WM_APP_SETTINGS_VISUAL: u32 = WM_APP + 10;
pub const WM_APP_SETTINGS_SYNC: u32 = WM_APP + 11;
pub const WM_APP_SETTINGS_RESET_POS: u32 = WM_APP + 12;
pub const WM_APP_SETTINGS_INTERVAL: u32 = WM_APP + 13;
pub const WM_APP_SETTINGS_OPEN_APP: u32 = WM_APP + 14;
pub const WM_APP_SETTINGS_REMINDERS: u32 = WM_APP + 15;

#[derive(Debug, Clone)]
pub struct SettingsVisualPatch {
    pub blur_mode: String,
    pub theme: String,
    pub blur_radius: u32,
    pub tint_pct: u8,
    pub zoom_pct: u32,
    pub show_lunar: bool,
    pub day_font_size: u8,
    pub day_font_weight: u32,
    pub auto_collapse_sec: u32,
    pub notify_enabled: bool,
    pub locked: bool,
    pub main_app_target: String,
}

const ID_BUNDLE_EDIT: isize = 201;
const ID_URL_EDIT: isize = 202;
const ID_SECRET_EDIT: isize = 203;
const ID_MAIN_APP_EDIT: isize = 204;
const ID_REM_TITLE_EDIT: isize = 205;
const ID_REM_DATE_EDIT: isize = 206;
const ID_REM_TIME_EDIT: isize = 207;
const ID_REM_NOTE_EDIT: isize = 208;

const ES_AUTOVSCROLL: u32 = 0x0040;
const EM_SETLIMITTEXT: u32 = 0x00C5;
const EM_SETPASSWORDCHAR: u32 = 0x00CC;
const EN_SETFOCUS: u32 = 0x0100;
const EN_KILLFOCUS: u32 = 0x0200;

const WM_ERASEBKGND: u32 = 0x0014;
const WM_SETICON: u32 = 0x0080;
const WM_CTLCOLOREDIT: u32 = 0x0133;
const WM_CTLCOLORSTATIC: u32 = 0x0138;
const WM_MOUSELEAVE: u32 = 0x02A3;
const ICON_SMALL: usize = 0;
const ICON_BIG: usize = 1;
const VK_ESCAPE: usize = 0x1B;
const DWMWCP_ROUND: i32 = 2;
const DWMWA_BORDER_COLOR: u32 = 34;

// GDI+ constants
const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000E_200B;
const UNIT_PIXEL: i32 = 2;
const FONT_STYLE_REGULAR: i32 = 0;
const FONT_STYLE_BOLD: i32 = 1;
const SMOOTHING_ANTI_ALIAS: i32 = 4;
const TEXT_RENDER_CLEARTYPE_GRID_FIT: i32 = 5;
const ALIGN_NEAR: i32 = 0;
const ALIGN_CENTER: i32 = 1;
const ALIGN_FAR: i32 = 2;
const FMT_FLAG_NO_WRAP: i32 = 0x1000;
const TRIMMING_ELLIPSIS_CHAR: i32 = 3;
const FILL_MODE_ALTERNATE: i32 = 0;

// Logical dimensions (scaled by GetDpiForSystem() / 96.0)
const WIN_W: f32 = 478.0;
const HDR_H: f32 = 50.0;
const TAB_BAR_Y: f32 = HDR_H;
const TAB_BAR_H: f32 = 34.0;
const WIN_H: f32 = 764.0 + TAB_BAR_H;
const REM_WIN_H: f32 = 640.0;

const CARD_X: f32 = 12.0;
const CARD_W: f32 = WIN_W - 24.0;
const INNER_X: f32 = CARD_X + 12.0;
const INNER_W: f32 = CARD_W - 24.0;
const HALF_GAP: f32 = 14.0;
const HALF_W: f32 = (INNER_W - HALF_GAP) * 0.5;
const RIGHT_COL_X: f32 = INNER_X + HALF_W + HALF_GAP;

// Tab 0 (Cài đặt) — Card 1: Google Sheets sync
const C1_Y: f32 = 58.0 + TAB_BAR_H;
const C1_H: f32 = 224.0;
const C1_H_COLLAPSED: f32 = 34.0;
const C1_COLLAPSE_DELTA: f32 = C1_H - C1_H_COLLAPSED;
const BUNDLE_Y: f32 = 99.0 + TAB_BAR_H;
const BUNDLE_H: f32 = 38.0;
const BTN_APPLY_Y: f32 = 142.0 + TAB_BAR_H;
const BTN_APPLY_H: f32 = 24.0;
const URL_Y: f32 = 172.0 + TAB_BAR_H;
const URL_H: f32 = 24.0;
const SECRET_Y: f32 = 201.0 + TAB_BAR_H;
const SECRET_H: f32 = 24.0;
const TOGGLE_SEC_W: f32 = 60.0;
const BTN_SAVE_Y: f32 = 230.0 + TAB_BAR_H;
const BTN_SAVE_H: f32 = 24.0;
const STATUS_Y: f32 = 257.0 + TAB_BAR_H;
const STATUS_H: f32 = 20.0;

// Tab 0 — Card 2: Glass, Zoom & Calendar
const C2_Y: f32 = 290.0 + TAB_BAR_H;
const C2_H: f32 = 256.0;
const ROW_BLUR_Y: f32 = 318.0 + TAB_BAR_H;
const ROW_THEME_Y: f32 = 345.0 + TAB_BAR_H;
const SLIDER_TOP_LBL_Y: f32 = 374.0 + TAB_BAR_H;
const SLIDER_TOP_Y: f32 = 389.0 + TAB_BAR_H;
const SLIDER_MID_LBL_Y: f32 = 411.0 + TAB_BAR_H;
const SLIDER_MID_Y: f32 = 426.0 + TAB_BAR_H;
const ROW_WEIGHT_Y: f32 = 451.0 + TAB_BAR_H;
const TOG_LUNAR_Y: f32 = 480.0 + TAB_BAR_H;
const PREVIEW_BOX_Y: f32 = 506.0 + TAB_BAR_H;
const PREVIEW_BOX_H: f32 = 32.0;

// Tab 0 — Card 3: Main app link & System
const C3_Y: f32 = 554.0 + TAB_BAR_H;
const C3_H: f32 = 166.0;
const MAIN_APP_Y: f32 = 580.0 + TAB_BAR_H;
const MAIN_APP_H: f32 = 24.0;
const BTN_PICK_APP_W: f32 = 72.0;
const BTN_TEST_APP_W: f32 = 58.0;
const ROW_INT_Y: f32 = 610.0 + TAB_BAR_H;
const ROW_AUTOHIDE_Y: f32 = 638.0 + TAB_BAR_H;
const TOG_NOTIFY_Y: f32 = 664.0 + TAB_BAR_H;
const TOG_AUTO_Y: f32 = 682.0 + TAB_BAR_H;
const TOG_LOCK_Y: f32 = 700.0 + TAB_BAR_H;

// Tab 0 — Footer
const FOOTER_Y: f32 = 728.0 + TAB_BAR_H;
const FOOTER_BTN_H: f32 = 26.0;

// Tab 1 (Nhắc việc) — Form card (92..316) & List card (324..596) & Footer (604..630)
const REM_FORM_Y: f32 = 92.0;
const REM_FORM_H: f32 = 224.0;
const REM_TITLE_Y: f32 = 118.0;
const REM_TITLE_H: f32 = 24.0;
const REM_DATE_ROW_Y: f32 = 148.0;
const REM_DATE_W: f32 = 112.0;
const REM_TIME_X: f32 = INNER_X + 38.0 + REM_DATE_W + 10.0 + 28.0;
const REM_TIME_W: f32 = 68.0;
const REM_CAL_X: f32 = REM_TIME_X + REM_TIME_W + 10.0;
const REM_CAL_W: f32 = INNER_X + INNER_W - REM_CAL_X;
const REM_REPEAT_Y: f32 = 178.0;
const REM_BEFORE_Y: f32 = 206.0;
const REM_NOTE_Y: f32 = 235.0;
const REM_NOTE_H: f32 = 24.0;
const REM_BTN_Y: f32 = 265.0;
const REM_BTN_H: f32 = 24.0;
const REM_STATUS_Y: f32 = 292.0;
const REM_STATUS_H: f32 = 18.0;

const REM_LIST_Y: f32 = 324.0;
const REM_LIST_H: f32 = 272.0;
const REM_LIST_BODY_Y: f32 = 354.0;
const REM_LIST_BODY_H: f32 = 234.0;
const REM_FOOTER_Y: f32 = 604.0;

const fn argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

struct SettingsPalette {
    bg: u32,
    hdr: u32,
    card: u32,
    input: u32,
    input_gdi: COLORREF,
    input_text_gdi: COLORREF,
    border: u32,
    border_subtle: u32,
    accent: u32,
    accent_btn: u32,
    accent_btn_hov: u32,
    accent_soft: u32,
    accent_border: u32,
    sec_btn: u32,
    sec_btn_hov: u32,
    track: u32,
    toggle_off: u32,
    text: u32,
    text_sec: u32,
    text_muted: u32,
    on_primary: u32,
    success: u32,
    error: u32,
    danger_hov: u32,
    hover_wash: u32,
    hdr_top_line: u32,
    sun_active_bg: u32,
    sun_active_fg: u32,
    sun_active_bdr: u32,
}

const DARK_PAL: SettingsPalette = SettingsPalette {
    bg: argb(255, 11, 17, 32),           // #0B1120
    hdr: argb(255, 15, 23, 42),          // #0F172A
    card: argb(255, 17, 25, 44),         // #11192C
    input: argb(255, 10, 15, 28),        // #0A0F1C
    input_gdi: rgb(10, 15, 28),
    input_text_gdi: rgb(248, 250, 252),
    border: argb(255, 39, 53, 79),       // #27354F
    border_subtle: argb(255, 30, 41, 59), // #1E293B
    accent: argb(255, 56, 189, 248),     // #38BDF8
    accent_btn: argb(255, 2, 132, 199),  // #0284C7
    accent_btn_hov: argb(255, 14, 165, 233), // #0EA5E9
    accent_soft: argb(52, 56, 189, 248),
    accent_border: argb(190, 56, 189, 248),
    sec_btn: argb(255, 26, 36, 58),
    sec_btn_hov: argb(255, 36, 49, 77),
    track: argb(255, 30, 41, 59),
    toggle_off: argb(255, 45, 58, 84),
    text: argb(255, 255, 255, 255),
    text_sec: argb(255, 226, 232, 240),
    text_muted: argb(255, 148, 163, 184),
    on_primary: argb(255, 255, 255, 255),
    success: argb(255, 52, 211, 153),
    error: argb(255, 248, 113, 113),
    danger_hov: argb(200, 239, 68, 68),
    hover_wash: argb(28, 255, 255, 255),
    hdr_top_line: argb(135, 56, 189, 248),
    sun_active_bg: argb(54, 245, 158, 11),
    sun_active_fg: argb(255, 245, 158, 11),
    sun_active_bdr: argb(175, 245, 158, 11),
};

const LIGHT_PAL: SettingsPalette = SettingsPalette {
    bg: argb(255, 238, 242, 247),         // #EEF2F7
    hdr: argb(255, 255, 255, 255),        // #FFFFFF
    card: argb(255, 255, 255, 255),       // #FFFFFF
    input: argb(255, 241, 245, 249),      // #F1F5F9
    input_gdi: rgb(241, 245, 249),
    input_text_gdi: rgb(15, 23, 42),
    border: argb(255, 203, 213, 225),     // #CBD5E1
    border_subtle: argb(255, 226, 232, 240), // #E2E8F0
    accent: argb(255, 2, 132, 199),       // #0284C7
    accent_btn: argb(255, 2, 132, 199),
    accent_btn_hov: argb(255, 3, 105, 161),
    accent_soft: argb(32, 2, 132, 199),
    accent_border: argb(170, 2, 132, 199),
    sec_btn: argb(255, 241, 245, 249),
    sec_btn_hov: argb(255, 226, 232, 240),
    track: argb(255, 203, 213, 225),
    toggle_off: argb(255, 203, 213, 225),
    text: argb(255, 15, 23, 42),
    text_sec: argb(255, 51, 65, 85),
    text_muted: argb(255, 100, 116, 139),
    on_primary: argb(255, 255, 255, 255),
    success: argb(255, 5, 150, 105),
    error: argb(255, 220, 38, 38),
    danger_hov: argb(220, 239, 68, 68),
    hover_wash: argb(18, 15, 23, 42),
    hdr_top_line: argb(165, 2, 132, 199),
    sun_active_bg: argb(42, 245, 158, 11),
    sun_active_fg: argb(255, 217, 119, 6),
    sun_active_bdr: argb(165, 217, 119, 6),
};

fn active_palette(ui_dark: bool) -> &'static SettingsPalette {
    if ui_dark {
        &DARK_PAL
    } else {
        &LIGHT_PAL
    }
}

const STATUS_INFO: u8 = 0;
const STATUS_SUCCESS: u8 = 1;
const STATUS_ERROR: u8 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
enum HitId {
    DragHeader,
    TabSettings,
    TabReminders,
    ThemeMoon,
    ThemeSun,
    CloseHeader,
    CloseFooter,
    ToggleSyncSection,
    ApplyBundle,
    ToggleSecret,
    SaveSync,
    BlurMode(u8), // 0=wallpaper, 1=dwm_blur, 2=acrylic
    Theme(u8),    // 0=dark, 1=light, 2=clear
    SliderBlur,
    SliderTint,
    SliderZoom,
    SliderDaySize,
    DayWeight(u8), // 0=300, 1=400, 2=500, 3=600, 4=700
    ToggleLunar,
    BrowseMainApp,
    TestMainApp,
    Interval(u8),        // 0=5, 1=10, 2=15, 3=30, 4=60, 5=1440
    AutoCollapseSec(u8), // 0=15s, 1=30s, 2=45s, 3=60s, 4=0 (off)
    ToggleNotify,
    ToggleAutostart,
    ToggleLocked,
    ResetPos,
    // Reminders tab actions
    RemCalType(u8),   // 0=solar, 1=lunar
    RemRepeat(u8),    // 0=none, 1=monthly, 2=yearly
    RemBefore(u8),    // 0=0m, 1=15m, 2=30m, 3=60m
    RemSave,
    RemCancelEdit,
    RemFilter(u8),    // 0=upcoming, 1=all, 2=done
    RemToggleDone(String),
    RemEdit(String),
    RemDelete(String),
}

#[derive(Debug, Clone)]
struct HitRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    id: HitId,
}

impl HitRect {
    fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

struct SettingsCtx {
    hwnd: HWND,
    main_hwnd: HWND,
    scale: f32,
    width: u32,
    height: u32,
    ui_dark: bool,
    edit_font: HFONT,
    edit_brush: HBRUSH,
    secret_hidden: bool,
    sync_expanded: bool,
    active_tab: u8, // 0=Cài đặt, 1=Nhắc việc
    focused_edit: isize,
    status_msg: String,
    status_tone: u8,
    spreadsheet_name: String,
    data_folder: String,
    blur_mode: String,
    theme: String,
    blur_radius: u32,
    tint_pct: u8,
    zoom_pct: u32,
    show_lunar: bool,
    day_font_size: u8,
    day_font_weight: u32,
    auto_collapse_sec: u32,
    main_app_target: String,
    sync_interval_min: u32,
    notify_enabled: bool,
    autostart_enabled: bool,
    locked: bool,
    web_app_url: String,
    secret: String,
    ctrl_bundle: HWND,
    ctrl_url: HWND,
    ctrl_secret: HWND,
    ctrl_main_app: HWND,
    // Reminders tab state & edit controls
    reminders: Vec<ReminderItem>,
    rem_editing_id: Option<String>,
    rem_cal_type: ReminderCalType,
    rem_repeat: ReminderRepeat,
    rem_before_min: u32,
    rem_filter: u8, // 0=upcoming, 1=all, 2=done
    rem_scroll_y: f32,
    rem_max_scroll: f32,
    rem_status_msg: String,
    rem_status_tone: u8,
    ctrl_rem_title: HWND,
    ctrl_rem_date: HWND,
    ctrl_rem_time: HWND,
    ctrl_rem_note: HWND,
    hover: Option<HitId>,
    tracking_leave: bool,
    dragging_win: bool,
    dragging_slider: Option<u8>, // 0=blur, 1=tint, 2=zoom, 3=day_size
    drag_start_cursor: POINT,
    drag_start_win: POINT,
    hits: Vec<HitRect>,
    canvas_bgra: Vec<u8>,
}

thread_local! {
    static SETTINGS_CTX: RefCell<Option<SettingsCtx>> = const { RefCell::new(None) };
    static CLASS_REGISTERED: RefCell<bool> = const { RefCell::new(false) };
    // Standalone EDIT paint style initialized BEFORE CreateWindowExW so the very first
    // WM_CTLCOLOREDIT never falls back to DefWindowProcW's bright white brush!
    static ACTIVE_EDIT_BRUSH: Cell<isize> = const { Cell::new(0) };
    static ACTIVE_EDIT_BG: Cell<COLORREF> = const { Cell::new(DARK_PAL.input_gdi) };
    static ACTIVE_EDIT_FG: Cell<COLORREF> = const { Cell::new(DARK_PAL.input_text_gdi) };
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn to_wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn sp(val: f32, scale: f32) -> i32 {
    (val * scale).round() as i32
}

unsafe fn make_edit_font(scale: f32) -> HFONT {
    let face = to_wide_z("Segoe UI");
    let px = -(11.5 * scale).round().max(10.0) as i32;
    CreateFontW(px, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr())
}

unsafe fn get_window_text(hwnd: HWND) -> String {
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; len as usize + 1];
    let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1);
    String::from_utf16_lossy(&buf[..copied.max(0) as usize])
}

unsafe fn set_text(hwnd: HWND, text: &str) {
    let w = to_wide_z(text);
    SetWindowTextW(hwnd, w.as_ptr());
}

unsafe fn apply_dwm_frame(hwnd: HWND, ui_dark: bool) {
    let dark: i32 = if ui_dark { 1 } else { 0 };
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
        &dark as *const i32 as *const _,
        std::mem::size_of::<i32>() as u32,
    );
    let corner: i32 = DWMWCP_ROUND;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE as u32,
        &corner as *const i32 as *const _,
        std::mem::size_of::<i32>() as u32,
    );
    let border_col: COLORREF = if ui_dark {
        rgb(44, 62, 92)
    } else {
        rgb(203, 213, 225)
    };
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_BORDER_COLOR,
        &border_col as *const COLORREF as *const _,
        std::mem::size_of::<COLORREF>() as u32,
    );
}

unsafe fn sync_edit_brush(ctx: &mut SettingsCtx) {
    let pal = active_palette(ctx.ui_dark);
    let new_brush = CreateSolidBrush(pal.input_gdi);
    let old_brush = ctx.edit_brush;
    ctx.edit_brush = new_brush;
    ACTIVE_EDIT_BRUSH.with(|b| b.set(new_brush as isize));
    ACTIVE_EDIT_BG.with(|c| c.set(pal.input_gdi));
    ACTIVE_EDIT_FG.with(|c| c.set(pal.input_text_gdi));
    if !old_brush.is_null() {
        DeleteObject(old_brush as _);
    }
}

unsafe fn refresh_edit_controls(hwnd: HWND, edits: &[HWND]) {
    for &h in edits {
        if !h.is_null() {
            InvalidateRect(h, null(), 1);
        }
    }
    InvalidateRect(hwnd, null(), 0);
}

unsafe fn sync_settings_layout(hwnd: HWND) {
    let layout = SETTINGS_CTX.with(|cell| {
        let Ok(mut guard) = cell.try_borrow_mut() else {
            return None;
        };
        let c = guard.as_mut()?;
        let dy = if c.sync_expanded { 0.0 } else { -C1_COLLAPSE_DELTA };
        let logical_h = if c.active_tab == 1 {
            REM_WIN_H
        } else {
            WIN_H + dy
        };
        let new_h = (logical_h * c.scale).round() as u32;
        c.height = new_h;
        c.canvas_bgra.resize((c.width * new_h * 4) as usize, 0);
        Some((
            c.active_tab,
            c.sync_expanded,
            c.scale,
            c.width,
            new_h,
            dy,
            [c.ctrl_bundle, c.ctrl_url, c.ctrl_secret, c.ctrl_main_app],
            [
                c.ctrl_rem_title,
                c.ctrl_rem_date,
                c.ctrl_rem_time,
                c.ctrl_rem_note,
            ],
        ))
    });
    if let Some((tab, expanded, scale, w, h, dy, set_ctrls, rem_ctrls)) = layout {
        let sw_sync = if tab == 0 && expanded { SW_SHOW } else { SW_HIDE };
        let sw_main = if tab == 0 { SW_SHOW } else { SW_HIDE };
        let sw_rem = if tab == 1 { SW_SHOW } else { SW_HIDE };

        ShowWindow(set_ctrls[0], sw_sync);
        ShowWindow(set_ctrls[1], sw_sync);
        ShowWindow(set_ctrls[2], sw_sync);
        ShowWindow(set_ctrls[3], sw_main);
        for h_rem in rem_ctrls {
            ShowWindow(h_rem, sw_rem);
        }

        if tab == 0 {
            let pad_in = 8.0;
            SetWindowPos(
                set_ctrls[3],
                null_mut(),
                sp(INNER_X + pad_in, scale),
                sp(MAIN_APP_Y + dy + 4.0, scale),
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER,
            );
        }
        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            w as i32,
            h as i32,
            SWP_NOMOVE | SWP_NOZORDER,
        );
        let all = [
            set_ctrls[0],
            set_ctrls[1],
            set_ctrls[2],
            set_ctrls[3],
            rem_ctrls[0],
            rem_ctrls[1],
            rem_ctrls[2],
            rem_ctrls[3],
        ];
        refresh_edit_controls(hwnd, &all);
    }
}

pub fn notify_reminders_updated() {
    let dlg = SETTINGS_CTX.with(|cell| {
        let Ok(mut guard) = cell.try_borrow_mut() else {
            return None;
        };
        let c = guard.as_mut()?;
        c.reminders = load_reminders();
        Some(c.hwnd)
    });
    if let Some(h) = dlg {
        if !h.is_null() {
            unsafe {
                InvalidateRect(h, null(), 0);
            }
        }
    }
}

unsafe fn create_edit(
    hinst: HINSTANCE,
    parent: HWND,
    text: &str,
    style: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    id: isize,
    font: HFONT,
    max_len: usize,
) -> HWND {
    let c = to_wide_z("EDIT");
    let t = to_wide_z(text);
    let hwnd = CreateWindowExW(
        0,
        c.as_ptr(),
        t.as_ptr(),
        style | WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        x,
        y,
        w,
        h,
        parent,
        id as HWND,
        hinst,
        null(),
    );
    if !hwnd.is_null() {
        SendMessageW(hwnd, WM_SETFONT, font as WPARAM, 1);
        SendMessageW(hwnd, EM_SETLIMITTEXT, max_len, 0);
    }
    hwnd
}

pub fn take_pending_visual_patch() -> Option<SettingsVisualPatch> {
    SETTINGS_CTX.with(|cell| {
        let Ok(guard) = cell.try_borrow() else {
            return None;
        };
        guard.as_ref().map(|c| SettingsVisualPatch {
            blur_mode: c.blur_mode.clone(),
            theme: c.theme.clone(),
            blur_radius: c.blur_radius,
            tint_pct: c.tint_pct,
            zoom_pct: c.zoom_pct,
            show_lunar: c.show_lunar,
            day_font_size: c.day_font_size,
            day_font_weight: c.day_font_weight,
            auto_collapse_sec: c.auto_collapse_sec,
            notify_enabled: c.notify_enabled,
            locked: c.locked,
            main_app_target: c.main_app_target.clone(),
        })
    })
}

pub fn take_pending_main_app_target() -> Option<String> {
    SETTINGS_CTX.with(|cell| {
        let Ok(guard) = cell.try_borrow() else {
            return None;
        };
        guard.as_ref().map(|c| c.main_app_target.clone())
    })
}

pub fn take_pending_sync_creds() -> Option<(String, String)> {
    SETTINGS_CTX.with(|cell| {
        let Ok(guard) = cell.try_borrow() else {
            return None;
        };
        guard
            .as_ref()
            .map(|c| (c.web_app_url.clone(), c.secret.clone()))
    })
}

pub fn take_pending_interval() -> Option<u32> {
    SETTINGS_CTX.with(|cell| {
        let Ok(guard) = cell.try_borrow() else {
            return None;
        };
        guard.as_ref().map(|c| c.sync_interval_min)
    })
}

pub fn set_settings_status(msg: &str) {
    let lower = msg.to_lowercase();
    let tone = if lower.contains("thành công") || lower.contains("đã đồng bộ") || lower.contains("đã giải mã") {
        STATUS_SUCCESS
    } else if lower.contains("lỗi")
        || lower.contains("không ")
        || lower.contains("thất bại")
        || lower.contains("thiếu")
        || lower.contains("hết hạn")
        || lower.contains("quá thời gian")
    {
        STATUS_ERROR
    } else {
        STATUS_INFO
    };
    update_status_inline(msg, tone);
}

fn update_status_inline(msg: &str, tone: u8) {
    let dlg = SETTINGS_CTX.with(|cell| {
        let Ok(mut guard) = cell.try_borrow_mut() else {
            return None;
        };
        let c = guard.as_mut()?;
        c.status_msg = msg.to_string();
        c.status_tone = tone;
        Some(c.hwnd)
    });
    if let Some(h) = dlg {
        if !h.is_null() {
            unsafe {
                InvalidateRect(h, null(), 0);
            }
        }
    }
}

pub fn open_settings_dialog(main_hwnd: HWND, cfg: &WidgetConfig) {
    open_settings_dialog_tab(main_hwnd, cfg, 0, None);
}

pub fn open_settings_dialog_tab(
    main_hwnd: HWND,
    cfg: &WidgetConfig,
    initial_tab: u8,
    prefill_date_iso: Option<&str>,
) {
    let existing = SETTINGS_CTX.with(|cell| {
        let Ok(mut guard) = cell.try_borrow_mut() else {
            return None;
        };
        let c = guard.as_mut()?;
        c.active_tab = initial_tab.min(1);
        c.reminders = load_reminders();
        let prefill_ctrl = if let Some(iso) = prefill_date_iso {
            c.rem_editing_id = None;
            c.rem_cal_type = ReminderCalType::Solar;
            c.rem_status_msg = format!(
                "Điền nội dung nhắc cho ngày {}.",
                format_date_input_from_iso(iso, ReminderCalType::Solar)
            );
            c.rem_status_tone = STATUS_INFO;
            Some((
                c.ctrl_rem_date,
                format_date_input_from_iso(iso, ReminderCalType::Solar),
                c.ctrl_rem_title,
            ))
        } else {
            None
        };
        Some((c.hwnd, prefill_ctrl))
    });
    if let Some((h, prefill_ctrl)) = existing {
        if !h.is_null() {
            unsafe {
                if let Some((cd, date_txt, ct)) = prefill_ctrl {
                    set_text(cd, &date_txt);
                    set_text(ct, "");
                }
                sync_settings_layout(h);
                ShowWindow(h, SW_SHOW);
                SetForegroundWindow(h);
            }
            return;
        }
    }

    unsafe {
        let hinst = GetModuleHandleW(null());
        let cls_name = to_wide_z("QLVB_PureSettings_GlassClass");
        let app_icon = LoadIconW(hinst, 1 as *const u16);

        let need_reg = CLASS_REGISTERED.with(|r| !*r.borrow());
        if need_reg {
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(settings_wndproc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: app_icon,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: cls_name.as_ptr(),
            };
            RegisterClassW(&wc);
            CLASS_REGISTERED.with(|r| *r.borrow_mut() = true);
        }

        let ui_dark = cfg.theme != "light";
        let pal = active_palette(ui_dark);

        // Initialize EDIT brush & colors BEFORE CreateWindowExW so no white paint ever happens!
        let edit_brush = CreateSolidBrush(pal.input_gdi);
        ACTIVE_EDIT_BRUSH.with(|b| b.set(edit_brush as isize));
        ACTIVE_EDIT_BG.with(|c| c.set(pal.input_gdi));
        ACTIVE_EDIT_FG.with(|c| c.set(pal.input_text_gdi));

        let active_tab = initial_tab.min(1);
        let sync_expanded = cfg.web_app_url.trim().is_empty() || cfg.secret.trim().is_empty();
        let dy = if sync_expanded { 0.0 } else { -C1_COLLAPSE_DELTA };
        let logical_h = if active_tab == 1 { REM_WIN_H } else { WIN_H + dy };

        let dpi = GetDpiForSystem().max(96) as f32;
        let scale = dpi / 96.0;
        let w = (WIN_W * scale).round() as u32;
        let h = (logical_h * scale).round() as u32;

        let scr_w = GetSystemMetrics(SM_CXSCREEN);
        let scr_h = GetSystemMetrics(SM_CYSCREEN);
        let x = ((scr_w - w as i32) / 2).max(16);
        let top_margin = (28.0 * scale).round() as i32;
        let max_y = (scr_h - h as i32 - 16).max(12);
        let y = top_margin.min(max_y);

        let title = to_wide_z("Cài đặt QLVB Calendar");
        // Create initially hidden (no WS_VISIBLE) so SETTINGS_CTX is ready before first paint
        let hwnd = CreateWindowExW(
            0,
            cls_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_CLIPCHILDREN,
            x,
            y,
            w as i32,
            h as i32,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        if hwnd.is_null() {
            DeleteObject(edit_brush as _);
            ACTIVE_EDIT_BRUSH.with(|b| b.set(0));
            return;
        }

        if !app_icon.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL, app_icon as LPARAM);
            SendMessageW(hwnd, WM_SETICON, ICON_BIG, app_icon as LPARAM);
        }

        apply_dwm_frame(hwnd, ui_dark);

        let edit_font = make_edit_font(scale);
        let pad_in = 8.0;
        // NOTE: No WS_VSCROLL on bundle box so Windows never paints an ugly bright white scrollbar strip!
        let ctrl_bundle = create_edit(
            hinst,
            hwnd,
            "",
            ES_MULTILINE as u32 | ES_AUTOVSCROLL,
            sp(INNER_X + pad_in, scale),
            sp(BUNDLE_Y + 4.0, scale),
            sp(INNER_W - pad_in * 2.0, scale),
            sp(BUNDLE_H - 8.0, scale),
            ID_BUNDLE_EDIT,
            edit_font,
            65535,
        );
        let ctrl_url = create_edit(
            hinst,
            hwnd,
            &cfg.web_app_url,
            ES_AUTOHSCROLL as u32,
            sp(INNER_X + pad_in, scale),
            sp(URL_Y + 4.0, scale),
            sp(INNER_W - pad_in * 2.0, scale),
            sp(URL_H - 8.0, scale),
            ID_URL_EDIT,
            edit_font,
            4096,
        );
        let secret_box_w = INNER_W - TOGGLE_SEC_W - 6.0;
        let ctrl_secret = create_edit(
            hinst,
            hwnd,
            &cfg.secret,
            ES_AUTOHSCROLL as u32 | ES_PASSWORD as u32,
            sp(INNER_X + pad_in, scale),
            sp(SECRET_Y + 4.0, scale),
            sp(secret_box_w - pad_in * 2.0, scale),
            sp(SECRET_H - 8.0, scale),
            ID_SECRET_EDIT,
            edit_font,
            512,
        );

        let main_app_box_w = INNER_W - BTN_PICK_APP_W - BTN_TEST_APP_W - 10.0;
        let ctrl_main_app = create_edit(
            hinst,
            hwnd,
            &cfg.main_app_target,
            ES_AUTOHSCROLL as u32,
            sp(INNER_X + pad_in, scale),
            sp(MAIN_APP_Y + dy + 4.0, scale),
            sp(main_app_box_w - pad_in * 2.0, scale),
            sp(MAIN_APP_H - 8.0, scale),
            ID_MAIN_APP_EDIT,
            edit_font,
            2048,
        );
        let init_date_iso = prefill_date_iso.unwrap_or(&today_iso()).to_string();
        let init_date_str = format_date_input_from_iso(&init_date_iso, ReminderCalType::Solar);
        let ctrl_rem_title = create_edit(
            hinst,
            hwnd,
            "",
            ES_AUTOHSCROLL as u32,
            sp(INNER_X + 74.0 + pad_in, scale),
            sp(REM_TITLE_Y + 4.0, scale),
            sp(INNER_W - 74.0 - pad_in * 2.0, scale),
            sp(REM_TITLE_H - 8.0, scale),
            ID_REM_TITLE_EDIT,
            edit_font,
            240,
        );
        let ctrl_rem_date = create_edit(
            hinst,
            hwnd,
            &init_date_str,
            ES_AUTOHSCROLL as u32,
            sp(INNER_X + 38.0 + pad_in, scale),
            sp(REM_DATE_ROW_Y + 4.0, scale),
            sp(REM_DATE_W - pad_in * 2.0, scale),
            sp(24.0 - 8.0, scale),
            ID_REM_DATE_EDIT,
            edit_font,
            32,
        );
        let ctrl_rem_time = create_edit(
            hinst,
            hwnd,
            "",
            ES_AUTOHSCROLL as u32,
            sp(REM_TIME_X + pad_in, scale),
            sp(REM_DATE_ROW_Y + 4.0, scale),
            sp(REM_TIME_W - pad_in * 2.0, scale),
            sp(24.0 - 8.0, scale),
            ID_REM_TIME_EDIT,
            edit_font,
            16,
        );
        let ctrl_rem_note = create_edit(
            hinst,
            hwnd,
            "",
            ES_AUTOHSCROLL as u32,
            sp(INNER_X + 74.0 + pad_in, scale),
            sp(REM_NOTE_Y + 4.0, scale),
            sp(INNER_W - 74.0 - pad_in * 2.0, scale),
            sp(REM_NOTE_H - 8.0, scale),
            ID_REM_NOTE_EDIT,
            edit_font,
            400,
        );

        let sw_sync = if active_tab == 0 && sync_expanded { SW_SHOW } else { SW_HIDE };
        let sw_main = if active_tab == 0 { SW_SHOW } else { SW_HIDE };
        let sw_rem = if active_tab == 1 { SW_SHOW } else { SW_HIDE };
        ShowWindow(ctrl_bundle, sw_sync);
        ShowWindow(ctrl_url, sw_sync);
        ShowWindow(ctrl_secret, sw_sync);
        ShowWindow(ctrl_main_app, sw_main);
        ShowWindow(ctrl_rem_title, sw_rem);
        ShowWindow(ctrl_rem_date, sw_rem);
        ShowWindow(ctrl_rem_time, sw_rem);
        ShowWindow(ctrl_rem_note, sw_rem);

        let data_folder = resolve_data_dir()
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("QLVB_PureWidget_Data")
            .to_string();
        let reminders = load_reminders();
        let rem_status = if let Some(iso) = prefill_date_iso {
            format!(
                "Điền nội dung nhắc cho ngày {}.",
                format_date_input_from_iso(iso, ReminderCalType::Solar)
            )
        } else {
            "Ví dụ ngày: 20/01/2027 hoặc 15/12 (lặp hằng năm). Giờ trống = nhắc 08:00.".to_string()
        };

        SETTINGS_CTX.with(|cell| {
            *cell.borrow_mut() = Some(SettingsCtx {
                hwnd,
                main_hwnd,
                scale,
                width: w,
                height: h,
                ui_dark,
                edit_font,
                edit_brush,
                secret_hidden: true,
                sync_expanded,
                active_tab,
                focused_edit: 0,
                status_msg: "Sẵn sàng. Kéo thanh trượt để xem thay đổi trực tiếp trên Widget.".to_string(),
                status_tone: STATUS_INFO,
                spreadsheet_name: cfg
                    .spreadsheet_name
                    .clone()
                    .unwrap_or_else(|| "Chưa kết nối".to_string()),
                data_folder,
                blur_mode: cfg.blur_mode.clone(),
                theme: cfg.theme.clone(),
                blur_radius: cfg.blur_radius,
                tint_pct: cfg.tint_pct,
                zoom_pct: cfg.zoom_pct.clamp(85, 130),
                show_lunar: cfg.show_lunar,
                day_font_size: cfg.day_font_size.clamp(10, 18),
                day_font_weight: cfg.day_font_weight.clamp(300, 700),
                auto_collapse_sec: match cfg.auto_collapse_sec {
                    0 | 15 | 30 | 45 | 60 => cfg.auto_collapse_sec,
                    _ => 45,
                },
                main_app_target: cfg.main_app_target.clone(),
                sync_interval_min: cfg.sync_interval_min,
                notify_enabled: cfg.notify_enabled,
                autostart_enabled: is_autostart_enabled(),
                locked: cfg.locked,
                web_app_url: cfg.web_app_url.clone(),
                secret: cfg.secret.clone(),
                ctrl_bundle,
                ctrl_url,
                ctrl_secret,
                ctrl_main_app,
                reminders,
                rem_editing_id: None,
                rem_cal_type: ReminderCalType::Solar,
                rem_repeat: ReminderRepeat::None,
                rem_before_min: 15,
                rem_filter: 0,
                rem_scroll_y: 0.0,
                rem_max_scroll: 0.0,
                rem_status_msg: rem_status,
                rem_status_tone: STATUS_INFO,
                ctrl_rem_title,
                ctrl_rem_date,
                ctrl_rem_time,
                ctrl_rem_note,
                hover: None,
                tracking_leave: false,
                dragging_win: false,
                dragging_slider: None,
                drag_start_cursor: POINT { x: 0, y: 0 },
                drag_start_win: POINT { x: 0, y: 0 },
                hits: Vec::new(),
                canvas_bgra: vec![0u8; (w * h * 4) as usize],
            });
        });

        ShowWindow(hwnd, SW_SHOW);
        refresh_edit_controls(
            hwnd,
            &[
                ctrl_bundle,
                ctrl_url,
                ctrl_secret,
                ctrl_main_app,
                ctrl_rem_title,
                ctrl_rem_date,
                ctrl_rem_time,
                ctrl_rem_note,
            ],
        );
        SetForegroundWindow(hwnd);
    }
}

// ---------- GDI+ drawing helpers ----------

unsafe fn make_round_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> *mut GpPath {
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FILL_MODE_ALTERNATE, &mut path);
    let rad = r.max(0.5).min(w.min(h) * 0.5);
    let d = rad * 2.0;
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    path
}

unsafe fn fill_rr(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, r: f32, col: u32) {
    let path = make_round_path(x, y, w, h, r);
    let mut brush: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(col, &mut brush);
    GdipFillPath(g, brush as *mut GpBrush, path);
    GdipDeleteBrush(brush as *mut GpBrush);
    GdipDeletePath(path);
}

unsafe fn stroke_rr(
    g: *mut GpGraphics,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    col: u32,
    sw: f32,
) {
    let path = make_round_path(x, y, w, h, r);
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(col, sw, UNIT_PIXEL, &mut pen);
    GdipDrawPath(g, pen, path);
    GdipDeletePen(pen);
    GdipDeletePath(path);
}

unsafe fn draw_line(g: *mut GpGraphics, x1: f32, y1: f32, x2: f32, y2: f32, col: u32, sw: f32) {
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(col, sw, UNIT_PIXEL, &mut pen);
    GdipDrawLine(g, pen, x1, y1, x2, y2);
    GdipDeletePen(pen);
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_txt(
    g: *mut GpGraphics,
    family: *const GpFontFamily,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    size_px: f32,
    bold: bool,
    color: u32,
    h_align: i32,
    v_align: i32,
    wrap: bool,
) {
    if text.is_empty() || w <= 1.0 || h <= 1.0 {
        return;
    }
    let wide = to_wide(text);
    let mut font: *mut GpFont = null_mut();
    GdipCreateFont(
        family,
        size_px.round().max(8.0),
        if bold { FONT_STYLE_BOLD } else { FONT_STYLE_REGULAR },
        UNIT_PIXEL,
        &mut font,
    );
    let mut fmt: *mut GpStringFormat = null_mut();
    GdipCreateStringFormat(0, 0, &mut fmt);
    GdipSetStringFormatAlign(fmt, h_align);
    GdipSetStringFormatLineAlign(fmt, v_align);
    if !wrap {
        GdipSetStringFormatFlags(fmt, FMT_FLAG_NO_WRAP);
    }
    GdipSetStringFormatTrimming(fmt, TRIMMING_ELLIPSIS_CHAR);

    let mut brush: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(color, &mut brush);
    let rect = RectF {
        X: x.round(),
        Y: y.round(),
        Width: w.round().max(2.0),
        Height: h.round().max(2.0),
    };
    GdipDrawString(
        g,
        wide.as_ptr(),
        wide.len() as i32,
        font,
        &rect,
        fmt,
        brush as *const GpBrush,
    );
    GdipDeleteBrush(brush as *mut GpBrush);
    GdipDeleteStringFormat(fmt);
    GdipDeleteFont(font);
}

unsafe fn draw_cal_icon(g: *mut GpGraphics, x: f32, y: f32, sz: f32, col: u32) {
    let sw = (1.5 * sz / 14.0).max(1.2);
    stroke_rr(g, x + sz * 0.14, y + sz * 0.24, sz * 0.72, sz * 0.62, sz * 0.14, col, sw);
    draw_line(g, x + sz * 0.16, y + sz * 0.44, x + sz * 0.84, y + sz * 0.44, col, sw);
    draw_line(g, x + sz * 0.34, y + sz * 0.12, x + sz * 0.34, y + sz * 0.30, col, sw);
    draw_line(g, x + sz * 0.66, y + sz * 0.12, x + sz * 0.66, y + sz * 0.30, col, sw);
}

unsafe fn draw_sun_icon(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, col: u32) {
    let core = r * 0.44;
    fill_rr(g, cx - core, cy - core, core * 2.0, core * 2.0, core, col);
    let r1 = r * 0.70;
    let r2 = r * 1.00;
    let sw = (1.35 * r / 6.5).max(1.1);
    for i in 0..8 {
        let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
        draw_line(
            g,
            cx + ang.cos() * r1,
            cy + ang.sin() * r1,
            cx + ang.cos() * r2,
            cy + ang.sin() * r2,
            col,
            sw,
        );
    }
}

unsafe fn draw_moon_icon(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, fg: u32, cutout_bg: u32) {
    let outer = r * 0.86;
    fill_rr(g, cx - outer, cy - outer, outer * 2.0, outer * 2.0, outer, fg);
    let inner = r * 0.72;
    let ox = cx + r * 0.34;
    let oy = cy - r * 0.28;
    fill_rr(g, ox - inner, oy - inner, inner * 2.0, inner * 2.0, inner, cutout_bg);
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_button(
    g: *mut GpGraphics,
    family: *const GpFontFamily,
    pal: &SettingsPalette,
    s: f32,
    lx: f32,
    ly: f32,
    lw: f32,
    lh: f32,
    label: &str,
    primary: bool,
    hovered: bool,
    font_size: f32,
) {
    let bg = if primary {
        if hovered { pal.accent_btn_hov } else { pal.accent_btn }
    } else if hovered {
        pal.sec_btn_hov
    } else {
        pal.sec_btn
    };
    let bdr = if primary {
        if hovered { argb(255, 125, 211, 252) } else { argb(180, 56, 189, 248) }
    } else if hovered {
        pal.accent_border
    } else {
        pal.border
    };
    let tc = if primary { pal.on_primary } else { pal.text };
    fill_rr(g, lx * s, ly * s, lw * s, lh * s, 7.0 * s, bg);
    stroke_rr(g, lx * s, ly * s, lw * s, lh * s, 7.0 * s, bdr, 1.0);
    draw_txt(
        g,
        family,
        label,
        lx * s,
        ly * s,
        lw * s,
        lh * s,
        font_size * s,
        primary,
        tc,
        ALIGN_CENTER,
        ALIGN_CENTER,
        false,
    );
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_pill_choice(
    g: *mut GpGraphics,
    family: *const GpFontFamily,
    pal: &SettingsPalette,
    s: f32,
    lx: f32,
    ly: f32,
    lw: f32,
    lh: f32,
    label: &str,
    active: bool,
    hovered: bool,
) {
    let bg = if active {
        pal.accent_soft
    } else if hovered {
        pal.sec_btn_hov
    } else {
        pal.input
    };
    let bdr = if active {
        pal.accent_border
    } else if hovered {
        pal.border
    } else {
        pal.border_subtle
    };
    let tc = if active {
        pal.accent
    } else if hovered {
        pal.text
    } else {
        pal.text_muted
    };
    fill_rr(g, lx * s, ly * s, lw * s, lh * s, 6.0 * s, bg);
    stroke_rr(g, lx * s, ly * s, lw * s, lh * s, 6.0 * s, bdr, 1.0);
    draw_txt(
        g,
        family,
        label,
        lx * s,
        ly * s,
        lw * s,
        lh * s,
        9.8 * s,
        active,
        tc,
        ALIGN_CENTER,
        ALIGN_CENTER,
        false,
    );
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_slider(
    g: *mut GpGraphics,
    pal: &SettingsPalette,
    s: f32,
    lx: f32,
    ly: f32,
    lw: f32,
    lh: f32,
    val: f32,
    max_val: f32,
    hovered: bool,
) {
    let frac = (val / max_val.max(1.0)).clamp(0.0, 1.0);
    let track_h = 5.0 * s;
    let cy = (ly + lh * 0.5) * s;
    let tx = lx * s;
    let tw = lw * s;
    let knob_r = if hovered { 7.5 * s } else { 6.5 * s };
    let usable_w = (tw - knob_r * 2.0).max(1.0);
    let kx = tx + knob_r + usable_w * frac;

    fill_rr(g, tx, cy - track_h * 0.5, tw, track_h, track_h * 0.5, pal.track);
    if frac > 0.005 {
        fill_rr(
            g,
            tx,
            cy - track_h * 0.5,
            (kx - tx).max(track_h),
            track_h,
            track_h * 0.5,
            pal.accent_btn_hov,
        );
    }
    if hovered {
        fill_rr(
            g,
            kx - knob_r - 3.0 * s,
            cy - knob_r - 3.0 * s,
            (knob_r + 3.0 * s) * 2.0,
            (knob_r + 3.0 * s) * 2.0,
            knob_r + 3.0 * s,
            pal.accent_soft,
        );
    }
    fill_rr(g, kx - knob_r, cy - knob_r, knob_r * 2.0, knob_r * 2.0, knob_r, argb(255, 255, 255, 255));
    stroke_rr(g, kx - knob_r, cy - knob_r, knob_r * 2.0, knob_r * 2.0, knob_r, pal.accent, 1.8 * s.min(1.3));
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_toggle_row(
    g: *mut GpGraphics,
    family: *const GpFontFamily,
    pal: &SettingsPalette,
    s: f32,
    lx: f32,
    ly: f32,
    lw: f32,
    lh: f32,
    label: &str,
    on: bool,
    hovered: bool,
) {
    if hovered {
        fill_rr(g, (lx - 6.0) * s, ly * s, (lw + 12.0) * s, lh * s, 6.0 * s, pal.hover_wash);
    }
    draw_txt(
        g,
        family,
        label,
        lx * s,
        ly * s,
        (lw - 44.0) * s,
        lh * s,
        10.4 * s,
        false,
        if hovered { pal.text } else { pal.text_sec },
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
    );
    let sw_w = 34.0 * s;
    let sw_h = 16.0 * s;
    let sx = (lx + lw) * s - sw_w;
    let sy = (ly + lh * 0.5) * s - sw_h * 0.5;
    fill_rr(g, sx, sy, sw_w, sw_h, sw_h * 0.5, if on { pal.accent_btn_hov } else { pal.toggle_off });
    let knob = 12.0 * s;
    let kx = if on { sx + sw_w - knob - 2.0 * s } else { sx + 2.0 * s };
    let ky = sy + 2.0 * s;
    fill_rr(g, kx, ky, knob, knob, knob * 0.5, argb(255, 255, 255, 255));
}

unsafe fn render_settings_window(ctx: &mut SettingsCtx, paint_hdc: HDC) {
    let w = ctx.width as i32;
    let h = ctx.height as i32;
    let s = ctx.scale;
    let pal = active_palette(ctx.ui_dark);
    let total = (ctx.width * ctx.height * 4) as usize;
    if ctx.canvas_bgra.len() != total {
        ctx.canvas_bgra.resize(total, 0);
    }

    ctx.hits.clear();

    let mut bmp: *mut GpBitmap = null_mut();
    if GdipCreateBitmapFromScan0(
        w,
        h,
        w * 4,
        PIXEL_FORMAT_32BPP_PARGB,
        ctx.canvas_bgra.as_mut_ptr(),
        &mut bmp,
    ) != 0
        || bmp.is_null()
    {
        return;
    }

    let mut g: *mut GpGraphics = null_mut();
    if GdipGetImageGraphicsContext(bmp as *mut GpImage, &mut g) != 0 || g.is_null() {
        GdipDisposeImage(bmp as *mut GpImage);
        return;
    }

    GdipSetSmoothingMode(g, SMOOTHING_ANTI_ALIAS);
    GdipSetTextRenderingHint(g, TEXT_RENDER_CLEARTYPE_GRID_FIT);

    let fam_name = to_wide_z("Segoe UI");
    let mut family: *mut GpFontFamily = null_mut();
    if GdipCreateFontFamilyFromName(fam_name.as_ptr(), null_mut(), &mut family) != 0 {
        let fb = to_wide_z("Arial");
        GdipCreateFontFamilyFromName(fb.as_ptr(), null_mut(), &mut family);
    }

    // 1. Background + Header
    fill_rr(g, 0.0, 0.0, w as f32, h as f32, 0.0, pal.bg);
    fill_rr(g, 0.0, 0.0, w as f32, HDR_H * s, 0.0, pal.hdr);
    draw_line(g, 0.0, HDR_H * s, w as f32, HDR_H * s, pal.border_subtle, 1.0);
    draw_line(g, 0.0, 0.5, w as f32, 0.5, pal.hdr_top_line, 1.5 * s.min(1.3));

    // Header icon badge
    fill_rr(g, 12.0 * s, 10.0 * s, 30.0 * s, 30.0 * s, 8.0 * s, pal.accent_soft);
    stroke_rr(g, 12.0 * s, 10.0 * s, 30.0 * s, 30.0 * s, 8.0 * s, pal.accent_border, 1.0);
    draw_cal_icon(g, 18.0 * s, 16.0 * s, 18.0 * s, pal.accent);

    draw_txt(
        g,
        family,
        "Cài đặt QLVB Calendar",
        50.0 * s,
        7.0 * s,
        300.0 * s,
        20.0 * s,
        13.0 * s,
        true,
        pal.text,
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
    );
    draw_txt(
        g,
        family,
        "Thuần Rust · Siêu nhẹ · Không cần WebView2",
        50.0 * s,
        26.0 * s,
        300.0 * s,
        16.0 * s,
        9.2 * s,
        false,
        pal.text_muted,
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
    );

    // Header right buttons: [Moon] [Sun] [×]
    let btn_sz = 26.0;
    let btn_y = 12.0;
    let close_x = WIN_W - 14.0 - btn_sz;
    let sun_x = close_x - 6.0 - btn_sz;
    let moon_x = sun_x - 5.0 - btn_sz;

    // Moon (Dark mode)
    let hov_moon = ctx.hover == Some(HitId::ThemeMoon);
    let moon_active = ctx.ui_dark;
    let moon_bg = if moon_active {
        pal.accent_soft
    } else if hov_moon {
        pal.sec_btn_hov
    } else {
        pal.hdr
    };
    let moon_cutout = if moon_active {
        // Blend cutout cleanly over hdr (#0F172A) + accent_soft (alpha 52 #38BDF8)
        argb(255, 23, 57, 84)
    } else if hov_moon {
        pal.sec_btn_hov
    } else {
        pal.hdr
    };
    fill_rr(g, moon_x * s, btn_y * s, btn_sz * s, btn_sz * s, 7.0 * s, moon_bg);
    if moon_active || hov_moon {
        stroke_rr(
            g,
            moon_x * s,
            btn_y * s,
            btn_sz * s,
            btn_sz * s,
            7.0 * s,
            if moon_active { pal.accent_border } else { pal.border },
            1.0,
        );
    }
    draw_moon_icon(
        g,
        (moon_x + btn_sz * 0.5) * s,
        (btn_y + btn_sz * 0.5) * s,
        6.8 * s,
        if moon_active { pal.accent } else if hov_moon { pal.text } else { pal.text_muted },
        moon_cutout,
    );
    ctx.hits.push(HitRect { x: moon_x, y: btn_y, w: btn_sz, h: btn_sz, id: HitId::ThemeMoon });

    // Sun (Light mode)
    let hov_sun = ctx.hover == Some(HitId::ThemeSun);
    let sun_active = !ctx.ui_dark;
    let sun_bg = if sun_active {
        pal.sun_active_bg
    } else if hov_sun {
        pal.sec_btn_hov
    } else {
        pal.hdr
    };
    fill_rr(g, sun_x * s, btn_y * s, btn_sz * s, btn_sz * s, 7.0 * s, sun_bg);
    if sun_active || hov_sun {
        stroke_rr(
            g,
            sun_x * s,
            btn_y * s,
            btn_sz * s,
            btn_sz * s,
            7.0 * s,
            if sun_active { pal.sun_active_bdr } else { pal.border },
            1.0,
        );
    }
    draw_sun_icon(
        g,
        (sun_x + btn_sz * 0.5) * s,
        (btn_y + btn_sz * 0.5) * s,
        6.8 * s,
        if sun_active { pal.sun_active_fg } else if hov_sun { pal.text } else { pal.text_muted },
    );
    ctx.hits.push(HitRect { x: sun_x, y: btn_y, w: btn_sz, h: btn_sz, id: HitId::ThemeSun });

    // Close button `×`
    let hov_close = ctx.hover == Some(HitId::CloseHeader);
    fill_rr(
        g,
        close_x * s,
        btn_y * s,
        btn_sz * s,
        btn_sz * s,
        7.0 * s,
        if hov_close { pal.danger_hov } else { argb(0, 0, 0, 0) },
    );
    draw_txt(
        g,
        family,
        "×",
        close_x * s,
        (btn_y - 1.5) * s,
        btn_sz * s,
        btn_sz * s,
        17.0 * s,
        true,
        if hov_close { argb(255, 255, 255, 255) } else { pal.text_muted },
        ALIGN_CENTER,
        ALIGN_CENTER,
        false,
    );
    ctx.hits.push(HitRect { x: close_x, y: btn_y, w: btn_sz, h: btn_sz, id: HitId::CloseHeader });
    ctx.hits.push(HitRect { x: 0.0, y: 0.0, w: moon_x - 6.0, h: HDR_H, id: HitId::DragHeader });

    // 1b. Segmented 2-Tab Bar: [Cài đặt] | [Nhắc việc (N)]
    fill_rr(g, 0.0, TAB_BAR_Y * s, w as f32, TAB_BAR_H * s, 0.0, pal.hdr);
    draw_line(g, 0.0, (TAB_BAR_Y + TAB_BAR_H) * s, w as f32, (TAB_BAR_Y + TAB_BAR_H) * s, pal.border_subtle, 1.0);
    let tab_pad_x = 12.0;
    let tab_gap = 6.0;
    let tab_w = (CARD_W - tab_gap) * 0.5;
    let tab_h = 24.0;
    let tab_y = TAB_BAR_Y + 5.0;
    let today_d = today_local_date();
    let upcoming_cnt = ctx
        .reminders
        .iter()
        .filter(|it| {
            if let Some(d) = next_occurrence_date(it, today_d) {
                !it.is_done_on(&format_iso(d))
            } else {
                false
            }
        })
        .count();
    let rem_tab_lbl = if upcoming_cnt > 0 {
        format!("Nhắc việc ({})", upcoming_cnt)
    } else {
        "Nhắc việc".to_string()
    };
    draw_pill_choice(
        g,
        family,
        pal,
        s,
        tab_pad_x,
        tab_y,
        tab_w,
        tab_h,
        "Cài đặt",
        ctx.active_tab == 0,
        ctx.hover == Some(HitId::TabSettings),
    );
    ctx.hits.push(HitRect { x: tab_pad_x, y: tab_y, w: tab_w, h: tab_h, id: HitId::TabSettings });
    draw_pill_choice(
        g,
        family,
        pal,
        s,
        tab_pad_x + tab_w + tab_gap,
        tab_y,
        tab_w,
        tab_h,
        &rem_tab_lbl,
        ctx.active_tab == 1,
        ctx.hover == Some(HitId::TabReminders),
    );
    ctx.hits.push(HitRect { x: tab_pad_x + tab_w + tab_gap, y: tab_y, w: tab_w, h: tab_h, id: HitId::TabReminders });

    let mut preview_box_y_opt: Option<f32> = None;
    if ctx.active_tab == 1 {
        render_reminders_tab_body(ctx, g, family, pal, w, h, s);
    } else {
    // 2. CARD 1: Đồng bộ Google Sheets (collapsible to save vertical space)
    let c1_h = if ctx.sync_expanded { C1_H } else { C1_H_COLLAPSED };
    let dy = if ctx.sync_expanded { 0.0 } else { -C1_COLLAPSE_DELTA };
    fill_rr(g, CARD_X * s, C1_Y * s, CARD_W * s, c1_h * s, 10.0 * s, pal.card);
    stroke_rr(g, CARD_X * s, C1_Y * s, CARD_W * s, c1_h * s, 10.0 * s, pal.border_subtle, 1.0);

    let sync_tog_w = if ctx.sync_expanded { 74.0 } else { 82.0 };
    let sync_tog_h = 20.0;
    let sync_tog_x = INNER_X + INNER_W - sync_tog_w;
    let sync_tog_y = if ctx.sync_expanded { C1_Y + 5.0 } else { C1_Y + (C1_H_COLLAPSED - sync_tog_h) * 0.5 };
    let title_y = if ctx.sync_expanded { C1_Y + 8.0 } else { C1_Y + (C1_H_COLLAPSED - 15.0) * 0.5 };
    draw_txt(
        g,
        family,
        "ĐỒNG BỘ GOOGLE SHEETS",
        INNER_X * s,
        title_y * s,
        190.0 * s,
        15.0 * s,
        9.5 * s,
        true,
        pal.accent,
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
    );
    if !ctx.sync_expanded {
        let is_conn = !ctx.web_app_url.trim().is_empty() && !ctx.secret.trim().is_empty();
        let (summary_lbl, summary_col) = if ctx.status_tone == STATUS_ERROR {
            ("Có lỗi · bấm mở", pal.error)
        } else if is_conn {
            ("• Đã kết nối", pal.success)
        } else {
            ("• Chưa cấu hình", pal.text_muted)
        };
        draw_txt(
            g,
            family,
            summary_lbl,
            (INNER_X + 168.0) * s,
            title_y * s,
            (sync_tog_x - (INNER_X + 172.0)).max(40.0) * s,
            15.0 * s,
            9.2 * s,
            false,
            summary_col,
            ALIGN_NEAR,
            ALIGN_CENTER,
            false,
        );
    }
    draw_button(
        g,
        family,
        pal,
        s,
        sync_tog_x,
        sync_tog_y,
        sync_tog_w,
        sync_tog_h,
        if ctx.sync_expanded { "Thu gọn ▴" } else { "Mở rộng ▾" },
        false,
        ctx.hover == Some(HitId::ToggleSyncSection),
        9.3,
    );
    ctx.hits.push(HitRect {
        x: INNER_X,
        y: C1_Y,
        w: INNER_W,
        h: if ctx.sync_expanded { 26.0 } else { C1_H_COLLAPSED },
        id: HitId::ToggleSyncSection,
    });

    if ctx.sync_expanded {
        draw_txt(g, family, "Dán mã nhanh QLVB_SYNC_V1:... hoặc nhập URL & SYNC_SECRET bên dưới", INNER_X * s, (C1_Y + 24.0) * s, INNER_W * s, 14.0 * s, 9.2 * s, false, pal.text_sec, ALIGN_NEAR, ALIGN_CENTER, false);

        let b_bdr = if ctx.focused_edit == ID_BUNDLE_EDIT { pal.accent } else { pal.border };
        fill_rr(g, INNER_X * s, BUNDLE_Y * s, INNER_W * s, BUNDLE_H * s, 7.0 * s, pal.input);
        stroke_rr(g, INNER_X * s, BUNDLE_Y * s, INNER_W * s, BUNDLE_H * s, 7.0 * s, b_bdr, if ctx.focused_edit == ID_BUNDLE_EDIT { 1.4 } else { 1.0 });

        draw_button(
            g,
            family,
            pal,
            s,
            INNER_X,
            BTN_APPLY_Y,
            INNER_W,
            BTN_APPLY_H,
            "Giải mã & Đồng bộ nhanh",
            true,
            ctx.hover == Some(HitId::ApplyBundle),
            10.4,
        );
        ctx.hits.push(HitRect { x: INNER_X, y: BTN_APPLY_Y, w: INNER_W, h: BTN_APPLY_H, id: HitId::ApplyBundle });

        let u_bdr = if ctx.focused_edit == ID_URL_EDIT { pal.accent } else { pal.border };
        fill_rr(g, INNER_X * s, URL_Y * s, INNER_W * s, URL_H * s, 7.0 * s, pal.input);
        stroke_rr(g, INNER_X * s, URL_Y * s, INNER_W * s, URL_H * s, 7.0 * s, u_bdr, if ctx.focused_edit == ID_URL_EDIT { 1.4 } else { 1.0 });

        let sec_box_w = INNER_W - TOGGLE_SEC_W - 6.0;
        let s_bdr = if ctx.focused_edit == ID_SECRET_EDIT { pal.accent } else { pal.border };
        fill_rr(g, INNER_X * s, SECRET_Y * s, sec_box_w * s, SECRET_H * s, 7.0 * s, pal.input);
        stroke_rr(g, INNER_X * s, SECRET_Y * s, sec_box_w * s, SECRET_H * s, 7.0 * s, s_bdr, if ctx.focused_edit == ID_SECRET_EDIT { 1.4 } else { 1.0 });

        let tog_x = INNER_X + sec_box_w + 6.0;
        draw_button(
            g,
            family,
            pal,
            s,
            tog_x,
            SECRET_Y,
            TOGGLE_SEC_W,
            SECRET_H,
            if ctx.secret_hidden { "Hiện" } else { "Ẩn" },
            false,
            ctx.hover == Some(HitId::ToggleSecret),
            10.0,
        );
        ctx.hits.push(HitRect { x: tog_x, y: SECRET_Y, w: TOGGLE_SEC_W, h: SECRET_H, id: HitId::ToggleSecret });

        draw_button(
            g,
            family,
            pal,
            s,
            INNER_X,
            BTN_SAVE_Y,
            INNER_W,
            BTN_SAVE_H,
            "Lưu & Kéo dữ liệu",
            false,
            ctx.hover == Some(HitId::SaveSync),
            10.4,
        );
        ctx.hits.push(HitRect { x: INNER_X, y: BTN_SAVE_Y, w: INNER_W, h: BTN_SAVE_H, id: HitId::SaveSync });

        let st_col = match ctx.status_tone {
            STATUS_SUCCESS => pal.success,
            STATUS_ERROR => pal.error,
            _ => pal.text_muted,
        };
        draw_txt(
            g,
            family,
            &ctx.status_msg,
            INNER_X * s,
            STATUS_Y * s,
            INNER_W * s,
            STATUS_H * s,
            9.4 * s,
            ctx.status_tone != STATUS_INFO,
            st_col,
            ALIGN_NEAR,
            ALIGN_CENTER,
            true,
        );
    }

    // 3. CARD 2: Kính mờ, Kích thước & Lịch Việt
    let c2_y = C2_Y + dy;
    let row_blur_y = ROW_BLUR_Y + dy;
    let row_theme_y = ROW_THEME_Y + dy;
    let slider_top_lbl_y = SLIDER_TOP_LBL_Y + dy;
    let slider_top_y = SLIDER_TOP_Y + dy;
    let slider_mid_lbl_y = SLIDER_MID_LBL_Y + dy;
    let slider_mid_y = SLIDER_MID_Y + dy;
    let row_weight_y = ROW_WEIGHT_Y + dy;
    let tog_lunar_y = TOG_LUNAR_Y + dy;
    let preview_box_y = PREVIEW_BOX_Y + dy;

    fill_rr(g, CARD_X * s, c2_y * s, CARD_W * s, C2_H * s, 10.0 * s, pal.card);
    stroke_rr(g, CARD_X * s, c2_y * s, CARD_W * s, C2_H * s, 10.0 * s, pal.border_subtle, 1.0);
    draw_txt(g, family, "KÍNH MỜ, KÍCH THƯỚC & LỊCH VIỆT", INNER_X * s, (c2_y + 9.0) * s, INNER_W * s, 15.0 * s, 9.5 * s, true, pal.accent, ALIGN_NEAR, ALIGN_CENTER, false);

    let lbl_w = 82.0;
    let seg_x = INNER_X + lbl_w;
    let seg_w = INNER_W - lbl_w;
    let seg_gap = 5.0;

    draw_txt(g, family, "Chế độ mờ", INNER_X * s, row_blur_y * s, lbl_w * s, 22.0 * s, 10.0 * s, false, pal.text_sec, ALIGN_NEAR, ALIGN_CENTER, false);
    let b_idx: u8 = match ctx.blur_mode.as_str() {
        "dwm_blur" => 1,
        "acrylic" => 2,
        _ => 0,
    };
    let p3_w = (seg_w - seg_gap * 2.0) / 3.0;
    for (i, lbl) in ["Mờ nền sâu", "DWM Blur", "Acrylic Win11"].iter().enumerate() {
        let px = seg_x + i as f32 * (p3_w + seg_gap);
        let id = HitId::BlurMode(i as u8);
        draw_pill_choice(g, family, pal, s, px, row_blur_y, p3_w, 22.0, lbl, b_idx == i as u8, ctx.hover.as_ref() == Some(&id));
        ctx.hits.push(HitRect { x: px, y: row_blur_y, w: p3_w, h: 22.0, id });
    }

    draw_txt(g, family, "Tông kính", INNER_X * s, row_theme_y * s, lbl_w * s, 22.0 * s, 10.0 * s, false, pal.text_sec, ALIGN_NEAR, ALIGN_CENTER, false);
    let t_idx: u8 = match ctx.theme.as_str() {
        "light" => 1,
        "clear" => 2,
        _ => 0,
    };
    for (i, lbl) in ["Tối", "Sáng", "Trong suốt"].iter().enumerate() {
        let px = seg_x + i as f32 * (p3_w + seg_gap);
        let id = HitId::Theme(i as u8);
        draw_pill_choice(g, family, pal, s, px, row_theme_y, p3_w, 22.0, lbl, t_idx == i as u8, ctx.hover.as_ref() == Some(&id));
        ctx.hits.push(HitRect { x: px, y: row_theme_y, w: p3_w, h: 22.0, id });
    }

    // Side-by-side slider row 1: Blur radius | Glass tint
    draw_txt(g, family, "Độ mờ nền", INNER_X * s, slider_top_lbl_y * s, (HALF_W - 48.0) * s, 14.0 * s, 9.6 * s, false, pal.text_sec, ALIGN_NEAR, ALIGN_CENTER, false);
    draw_txt(g, family, &format!("{} px", ctx.blur_radius), (INNER_X + HALF_W - 48.0) * s, slider_top_lbl_y * s, 48.0 * s, 14.0 * s, 10.0 * s, true, pal.accent, ALIGN_FAR, ALIGN_CENTER, false);
    let hov_sb = ctx.hover == Some(HitId::SliderBlur) || ctx.dragging_slider == Some(0);
    draw_slider(g, pal, s, INNER_X, slider_top_y, HALF_W, 16.0, ctx.blur_radius as f32, 36.0, hov_sb);
    ctx.hits.push(HitRect { x: INNER_X - 4.0, y: slider_top_y - 2.0, w: HALF_W + 8.0, h: 20.0, id: HitId::SliderBlur });

    draw_txt(g, family, "Độ phủ kính", RIGHT_COL_X * s, slider_top_lbl_y * s, (HALF_W - 48.0) * s, 14.0 * s, 9.6 * s, false, pal.text_sec, ALIGN_NEAR, ALIGN_CENTER, false);
    draw_txt(g, family, &format!("{}%", ctx.tint_pct), (RIGHT_COL_X + HALF_W - 48.0) * s, slider_top_lbl_y * s, 48.0 * s, 14.0 * s, 10.0 * s, true, pal.accent, ALIGN_FAR, ALIGN_CENTER, false);
    let hov_st = ctx.hover == Some(HitId::SliderTint) || ctx.dragging_slider == Some(1);
    draw_slider(g, pal, s, RIGHT_COL_X, slider_top_y, HALF_W, 16.0, ctx.tint_pct as f32, 85.0, hov_st);
    ctx.hits.push(HitRect { x: RIGHT_COL_X - 4.0, y: slider_top_y - 2.0, w: HALF_W + 8.0, h: 20.0, id: HitId::SliderTint });

    // Side-by-side slider row 2: Widget Zoom (85-130%) | Calendar day numeral size (10-18 px)
    draw_txt(g, family, "Kích thước Widget", INNER_X * s, slider_mid_lbl_y * s, (HALF_W - 50.0) * s, 14.0 * s, 9.6 * s, false, pal.text_sec, ALIGN_NEAR, ALIGN_CENTER, false);
    draw_txt(g, family, &format!("{}%", ctx.zoom_pct), (INNER_X + HALF_W - 50.0) * s, slider_mid_lbl_y * s, 50.0 * s, 14.0 * s, 10.0 * s, true, pal.accent, ALIGN_FAR, ALIGN_CENTER, false);
    let hov_sz = ctx.hover == Some(HitId::SliderZoom) || ctx.dragging_slider == Some(2);
    draw_slider(g, pal, s, INNER_X, slider_mid_y, HALF_W, 16.0, (ctx.zoom_pct.clamp(85, 130) - 85) as f32, 45.0, hov_sz);
    ctx.hits.push(HitRect { x: INNER_X - 4.0, y: slider_mid_y - 2.0, w: HALF_W + 8.0, h: 20.0, id: HitId::SliderZoom });

    draw_txt(g, family, "Cỡ số ngày lịch", RIGHT_COL_X * s, slider_mid_lbl_y * s, (HALF_W - 50.0) * s, 14.0 * s, 9.6 * s, false, pal.text_sec, ALIGN_NEAR, ALIGN_CENTER, false);
    draw_txt(g, family, &format!("{} px", ctx.day_font_size), (RIGHT_COL_X + HALF_W - 50.0) * s, slider_mid_lbl_y * s, 50.0 * s, 14.0 * s, 10.0 * s, true, pal.accent, ALIGN_FAR, ALIGN_CENTER, false);
    let hov_ds = ctx.hover == Some(HitId::SliderDaySize) || ctx.dragging_slider == Some(3);
    draw_slider(g, pal, s, RIGHT_COL_X, slider_mid_y, HALF_W, 16.0, (ctx.day_font_size.clamp(10, 18) - 10) as f32, 8.0, hov_ds);
    ctx.hits.push(HitRect { x: RIGHT_COL_X - 4.0, y: slider_mid_y - 2.0, w: HALF_W + 8.0, h: 20.0, id: HitId::SliderDaySize });

    // Calendar day numeral font weight pills (Thin 300 .. Bold 700)
    draw_txt(g, family, "Nét số ngày", INNER_X * s, row_weight_y * s, lbl_w * s, 22.0 * s, 10.0 * s, false, pal.text_sec, ALIGN_NEAR, ALIGN_CENTER, false);
    let w_idx: u8 = match ctx.day_font_weight {
        0..=349 => 0,
        350..=449 => 1,
        450..=549 => 2,
        550..=649 => 3,
        _ => 4,
    };
    let w_gap = 4.0;
    let p5_w = (seg_w - w_gap * 4.0) / 5.0;
    for (i, lbl) in ["Mảnh", "Thường", "Vừa", "Hơi đậm", "Đậm"].iter().enumerate() {
        let px = seg_x + i as f32 * (p5_w + w_gap);
        let id = HitId::DayWeight(i as u8);
        draw_pill_choice(g, family, pal, s, px, row_weight_y, p5_w, 22.0, lbl, w_idx == i as u8, ctx.hover.as_ref() == Some(&id));
        ctx.hits.push(HitRect { x: px, y: row_weight_y, w: p5_w, h: 22.0, id });
    }

    draw_toggle_row(g, family, pal, s, INNER_X, tog_lunar_y, INNER_W, 20.0, "Hiện Âm lịch, ngày lễ & cảnh báo hạn T7/CN", ctx.show_lunar, ctx.hover == Some(HitId::ToggleLunar));
    ctx.hits.push(HitRect { x: INNER_X - 4.0, y: tog_lunar_y, w: INNER_W + 8.0, h: 20.0, id: HitId::ToggleLunar });

    // Preview box background (exact ClearType sample numerals painted right before BitBlt!)
    fill_rr(g, INNER_X * s, preview_box_y * s, INNER_W * s, PREVIEW_BOX_H * s, 7.0 * s, pal.input);
    stroke_rr(g, INNER_X * s, preview_box_y * s, INNER_W * s, PREVIEW_BOX_H * s, 7.0 * s, pal.border_subtle, 1.0);
    draw_txt(
        g,
        family,
        &format!("Xem trước số ngày ({} px · {}):", ctx.day_font_size, ctx.day_font_weight),
        (INNER_X + 10.0) * s,
        preview_box_y * s,
        210.0 * s,
        PREVIEW_BOX_H * s,
        9.4 * s,
        false,
        pal.text_muted,
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
    );

    // 4. CARD 3: Liên kết QLVB PRO & Hệ thống
    let c3_y = C3_Y + dy;
    let main_app_y = MAIN_APP_Y + dy;
    let row_int_y = ROW_INT_Y + dy;
    let row_autohide_y = ROW_AUTOHIDE_Y + dy;
    let tog_notify_y = TOG_NOTIFY_Y + dy;
    let tog_auto_y = TOG_AUTO_Y + dy;
    let tog_lock_y = TOG_LOCK_Y + dy;
    let footer_y = FOOTER_Y + dy;

    fill_rr(g, CARD_X * s, c3_y * s, CARD_W * s, C3_H * s, 10.0 * s, pal.card);
    stroke_rr(g, CARD_X * s, c3_y * s, CARD_W * s, C3_H * s, 10.0 * s, pal.border_subtle, 1.0);
    draw_txt(g, family, "LIÊN KẾT QLVB PRO & HỆ THỐNG", INNER_X * s, (c3_y + 8.0) * s, INNER_W * s, 15.0 * s, 9.5 * s, true, pal.accent, ALIGN_NEAR, ALIGN_CENTER, false);

    let main_app_box_w = INNER_W - BTN_PICK_APP_W - BTN_TEST_APP_W - 10.0;
    let ma_bdr = if ctx.focused_edit == ID_MAIN_APP_EDIT { pal.accent } else { pal.border };
    fill_rr(g, INNER_X * s, main_app_y * s, main_app_box_w * s, MAIN_APP_H * s, 7.0 * s, pal.input);
    stroke_rr(g, INNER_X * s, main_app_y * s, main_app_box_w * s, MAIN_APP_H * s, 7.0 * s, ma_bdr, if ctx.focused_edit == ID_MAIN_APP_EDIT { 1.4 } else { 1.0 });

    let pick_x = INNER_X + main_app_box_w + 5.0;
    draw_button(
        g,
        family,
        pal,
        s,
        pick_x,
        main_app_y,
        BTN_PICK_APP_W,
        MAIN_APP_H,
        "Chọn file",
        false,
        ctx.hover == Some(HitId::BrowseMainApp),
        9.8,
    );
    ctx.hits.push(HitRect { x: pick_x, y: main_app_y, w: BTN_PICK_APP_W, h: MAIN_APP_H, id: HitId::BrowseMainApp });

    let test_x = pick_x + BTN_PICK_APP_W + 5.0;
    draw_button(
        g,
        family,
        pal,
        s,
        test_x,
        main_app_y,
        BTN_TEST_APP_W,
        MAIN_APP_H,
        "Mở thử",
        true,
        ctx.hover == Some(HitId::TestMainApp),
        9.8,
    );
    ctx.hits.push(HitRect { x: test_x, y: main_app_y, w: BTN_TEST_APP_W, h: MAIN_APP_H, id: HitId::TestMainApp });

    draw_txt(g, family, "Tự đồng bộ", INNER_X * s, row_int_y * s, lbl_w * s, 22.0 * s, 10.0 * s, false, pal.text_sec, ALIGN_NEAR, ALIGN_CENTER, false);
    let i_idx: u8 = match ctx.sync_interval_min {
        5 => 0,
        15 => 2,
        30 => 3,
        60 => 4,
        1440 => 5,
        _ => 1,
    };
    let int_gap = 4.0;
    let p6_w = (seg_w - int_gap * 5.0) / 6.0;
    for (i, lbl) in ["5p", "10p", "15p", "30p", "1 giờ", "1 ngày"].iter().enumerate() {
        let px = seg_x + i as f32 * (p6_w + int_gap);
        let id = HitId::Interval(i as u8);
        draw_pill_choice(g, family, pal, s, px, row_int_y, p6_w, 22.0, lbl, i_idx == i as u8, ctx.hover.as_ref() == Some(&id));
        ctx.hits.push(HitRect { x: px, y: row_int_y, w: p6_w, h: 22.0, id });
    }

    draw_txt(g, family, "Tự ẩn bảng", INNER_X * s, row_autohide_y * s, lbl_w * s, 22.0 * s, 10.0 * s, false, pal.text_sec, ALIGN_NEAR, ALIGN_CENTER, false);
    let ah_idx: u8 = match ctx.auto_collapse_sec {
        15 => 0,
        30 => 1,
        60 => 3,
        0 => 4,
        _ => 2,
    };
    let ah_gap = 4.0;
    let ah_w = (seg_w - ah_gap * 4.0) / 5.0;
    for (i, lbl) in ["15s", "30s", "45s", "60s", "Tắt"].iter().enumerate() {
        let px = seg_x + i as f32 * (ah_w + ah_gap);
        let id = HitId::AutoCollapseSec(i as u8);
        draw_pill_choice(g, family, pal, s, px, row_autohide_y, ah_w, 22.0, lbl, ah_idx == i as u8, ctx.hover.as_ref() == Some(&id));
        ctx.hits.push(HitRect { x: px, y: row_autohide_y, w: ah_w, h: 22.0, id });
    }

    draw_toggle_row(g, family, pal, s, INNER_X, tog_notify_y, INNER_W, 18.0, "Thông báo cảnh báo Windows (khay hệ thống)", ctx.notify_enabled, ctx.hover == Some(HitId::ToggleNotify));
    ctx.hits.push(HitRect { x: INNER_X - 4.0, y: tog_notify_y, w: INNER_W + 8.0, h: 18.0, id: HitId::ToggleNotify });

    draw_toggle_row(g, family, pal, s, INNER_X, tog_auto_y, INNER_W, 18.0, "Khởi động cùng Windows", ctx.autostart_enabled, ctx.hover == Some(HitId::ToggleAutostart));
    ctx.hits.push(HitRect { x: INNER_X - 4.0, y: tog_auto_y, w: INNER_W + 8.0, h: 18.0, id: HitId::ToggleAutostart });

    draw_toggle_row(g, family, pal, s, INNER_X, tog_lock_y, INNER_W, 18.0, "Khóa vị trí kéo thả trên Desktop", ctx.locked, ctx.hover == Some(HitId::ToggleLocked));
    ctx.hits.push(HitRect { x: INNER_X - 4.0, y: tog_lock_y, w: INNER_W + 8.0, h: 18.0, id: HitId::ToggleLocked });

    // 5. Footer
    let close_btn_w = 68.0;
    let reset_btn_w = 90.0;
    let close_btn_x = WIN_W - 14.0 - close_btn_w;
    let reset_btn_x = close_btn_x - 8.0 - reset_btn_w;
    let meta = format!("{} · {}", ctx.spreadsheet_name, ctx.data_folder);
    draw_txt(
        g,
        family,
        &meta,
        16.0 * s,
        footer_y * s,
        (reset_btn_x - 24.0) * s,
        FOOTER_BTN_H * s,
        9.4 * s,
        false,
        pal.text_muted,
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
    );

    draw_button(g, family, pal, s, reset_btn_x, footer_y, reset_btn_w, FOOTER_BTN_H, "Về góc phải", false, ctx.hover == Some(HitId::ResetPos), 10.0);
    ctx.hits.push(HitRect { x: reset_btn_x, y: footer_y, w: reset_btn_w, h: FOOTER_BTN_H, id: HitId::ResetPos });

    draw_button(g, family, pal, s, close_btn_x, footer_y, close_btn_w, FOOTER_BTN_H, "Đóng", true, ctx.hover == Some(HitId::CloseFooter), 10.2);
    ctx.hits.push(HitRect { x: close_btn_x, y: footer_y, w: close_btn_w, h: FOOTER_BTN_H, id: HitId::CloseFooter });
    preview_box_y_opt = Some(preview_box_y);
    }

    stroke_rr(g, 0.5, 0.5, w as f32 - 1.0, h as f32 - 1.0, 0.0, pal.border_subtle, 1.0);

    if !family.is_null() {
        GdipDeleteFontFamily(family);
    }
    GdipDeleteGraphics(g);
    GdipDisposeImage(bmp as *mut GpImage);

    let screen_dc = GetDC(null_mut());
    let mem_dc = CreateCompatibleDC(screen_dc);
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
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
        std::ptr::copy_nonoverlapping(ctx.canvas_bgra.as_ptr(), dib_bits as *mut u8, total);
        let old = SelectObject(mem_dc, hbmp as _);

        if let Some(preview_box_y) = preview_box_y_opt {
            // Paint live ClearType sample calendar day numerals using EXACT user size & weight
            let face = to_wide_z("Segoe UI");
            let p_px = -(ctx.day_font_size.clamp(10, 18) as f32 * s).round().max(10.0) as i32;
            let p_font = CreateFontW(p_px, 0, 0, 0, ctx.day_font_weight.clamp(300, 700) as i32, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
            let old_f = SelectObject(mem_dc, p_font as _);
            SetBkMode(mem_dc, 1); // TRANSPARENT
            let base_x = ((INNER_X + 230.0) * s).round() as i32;
            let box_top = (preview_box_y * s).round() as i32;
            let box_h = (PREVIEW_BOX_H * s).round() as i32;
            let samples: [(&str, COLORREF); 4] = [
                ("1", pal.input_text_gdi),
                ("15", pal.input_text_gdi),
                ("25", rgb(56, 189, 248)),
                ("30", if ctx.ui_dark { rgb(248, 113, 113) } else { rgb(220, 38, 38) }),
            ];
            let mut sx = base_x;
            let clip = RECT {
                left: (INNER_X * s).round() as i32,
                top: box_top,
                right: ((INNER_X + INNER_W - 8.0) * s).round() as i32,
                bottom: box_top + box_h,
            };
            for (txt, col) in samples {
                let wt = to_wide(txt);
                let mut sz = SIZE { cx: 0, cy: 0 };
                GetTextExtentPoint32W(mem_dc, wt.as_ptr(), wt.len() as i32, &mut sz);
                let ty = box_top + (box_h - sz.cy) / 2;
                SetTextColor(mem_dc, col);
                ExtTextOutW(mem_dc, sx, ty, 0x0004, &clip, wt.as_ptr(), wt.len() as u32, null());
                sx += sz.cx + (18.0 * s).round() as i32;
            }
            SelectObject(mem_dc, old_f);
            DeleteObject(p_font as _);
        }

        BitBlt(paint_hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old);
        DeleteObject(hbmp as _);
    }
    DeleteDC(mem_dc);
    ReleaseDC(null_mut(), screen_dc);
}

unsafe fn render_reminders_tab_body(
    ctx: &mut SettingsCtx,
    g: *mut GpGraphics,
    family: *mut GpFontFamily,
    pal: &SettingsPalette,
    _w: i32,
    _h: i32,
    s: f32,
) {
    let violet = if ctx.ui_dark {
        argb(255, 167, 139, 250) // #A78BFA
    } else {
        argb(255, 109, 40, 217) // #6D28D9
    };
    let violet_soft = if ctx.ui_dark {
        argb(46, 167, 139, 250)
    } else {
        argb(28, 124, 58, 237)
    };
    let violet_bdr = if ctx.ui_dark {
        argb(150, 167, 139, 250)
    } else {
        argb(130, 109, 40, 217)
    };

    // Card A: Add / Edit form
    fill_rr(g, CARD_X * s, REM_FORM_Y * s, CARD_W * s, REM_FORM_H * s, 10.0 * s, pal.card);
    stroke_rr(g, CARD_X * s, REM_FORM_Y * s, CARD_W * s, REM_FORM_H * s, 10.0 * s, pal.border_subtle, 1.0);
    let form_title = if ctx.rem_editing_id.is_some() {
        "ĐANG SỬA NHẮC VIỆC CÁ NHÂN"
    } else {
        "THÊM NHẮC VIỆC CÁ NHÂN"
    };
    draw_txt(g, family, form_title, INNER_X * s, (REM_FORM_Y + 7.0) * s, 260.0 * s, 15.0 * s, 9.5 * s, true, violet, ALIGN_NEAR, ALIGN_CENTER, false);
    draw_txt(g, family, "Lưu riêng trên máy · reminders.json", (INNER_X + 240.0) * s, (REM_FORM_Y + 7.0) * s, (INNER_W - 240.0) * s, 15.0 * s, 8.8 * s, false, pal.text_muted, ALIGN_FAR, ALIGN_CENTER, false);

    // Row 1: Title
    draw_txt(g, family, "Nội dung", INNER_X * s, REM_TITLE_Y * s, 72.0 * s, REM_TITLE_H * s, 9.8 * s, false, pal.text_sec, ALIGN_NEAR, ALIGN_CENTER, false);
    let t_bdr = if ctx.focused_edit == ID_REM_TITLE_EDIT { pal.accent } else { pal.border };
    fill_rr(g, (INNER_X + 74.0) * s, REM_TITLE_Y * s, (INNER_W - 74.0) * s, REM_TITLE_H * s, 7.0 * s, pal.input);
    stroke_rr(g, (INNER_X + 74.0) * s, REM_TITLE_Y * s, (INNER_W - 74.0) * s, REM_TITLE_H * s, 7.0 * s, t_bdr, if ctx.focused_edit == ID_REM_TITLE_EDIT { 1.4 } else { 1.0 });

    // Row 2: Date | Time | Solar/Lunar pills
    draw_txt(g, family, "Ngày", INNER_X * s, REM_DATE_ROW_Y * s, 36.0 * s, 24.0 * s, 9.8 * s, false, pal.text_sec, ALIGN_NEAR, ALIGN_CENTER, false);
    let d_bdr = if ctx.focused_edit == ID_REM_DATE_EDIT { pal.accent } else { pal.border };
    fill_rr(g, (INNER_X + 38.0) * s, REM_DATE_ROW_Y * s, REM_DATE_W * s, 24.0 * s, 7.0 * s, pal.input);
    stroke_rr(g, (INNER_X + 38.0) * s, REM_DATE_ROW_Y * s, REM_DATE_W * s, 24.0 * s, 7.0 * s, d_bdr, if ctx.focused_edit == ID_REM_DATE_EDIT { 1.4 } else { 1.0 });

    draw_txt(g, family, "Giờ", (REM_TIME_X - 28.0) * s, REM_DATE_ROW_Y * s, 26.0 * s, 24.0 * s, 9.8 * s, false, pal.text_sec, ALIGN_NEAR, ALIGN_CENTER, false);
    let tm_bdr = if ctx.focused_edit == ID_REM_TIME_EDIT { pal.accent } else { pal.border };
    fill_rr(g, REM_TIME_X * s, REM_DATE_ROW_Y * s, REM_TIME_W * s, 24.0 * s, 7.0 * s, pal.input);
    stroke_rr(g, REM_TIME_X * s, REM_DATE_ROW_Y * s, REM_TIME_W * s, 24.0 * s, 7.0 * s, tm_bdr, if ctx.focused_edit == ID_REM_TIME_EDIT { 1.4 } else { 1.0 });

    let cal_gap = 4.0;
    let cal_pw = (REM_CAL_W - cal_gap) * 0.5;
    for (i, lbl) in ["Dương", "Âm"].iter().enumerate() {
        let px = REM_CAL_X + i as f32 * (cal_pw + cal_gap);
        let id = HitId::RemCalType(i as u8);
        let active = (i == 0 && ctx.rem_cal_type == ReminderCalType::Solar)
            || (i == 1 && ctx.rem_cal_type == ReminderCalType::Lunar);
        draw_pill_choice(g, family, pal, s, px, REM_DATE_ROW_Y + 1.0, cal_pw, 22.0, lbl, active, ctx.hover.as_ref() == Some(&id));
        ctx.hits.push(HitRect { x: px, y: REM_DATE_ROW_Y + 1.0, w: cal_pw, h: 22.0, id });
    }

    // Row 3: Repeat
    let lbl_w = 74.0;
    let seg_x = INNER_X + lbl_w;
    let seg_w = INNER_W - lbl_w;
    draw_txt(g, family, "Lặp lại", INNER_X * s, REM_REPEAT_Y * s, lbl_w * s, 22.0 * s, 9.8 * s, false, pal.text_sec, ALIGN_NEAR, ALIGN_CENTER, false);
    let r_gap = 5.0;
    let r_pw = (seg_w - r_gap * 2.0) / 3.0;
    let rep_idx: u8 = match ctx.rem_repeat {
        ReminderRepeat::None => 0,
        ReminderRepeat::Monthly => 1,
        ReminderRepeat::Yearly => 2,
    };
    for (i, lbl) in ["1 lần", "Hằng tháng", "Hằng năm"].iter().enumerate() {
        let px = seg_x + i as f32 * (r_pw + r_gap);
        let id = HitId::RemRepeat(i as u8);
        draw_pill_choice(g, family, pal, s, px, REM_REPEAT_Y, r_pw, 22.0, lbl, rep_idx == i as u8, ctx.hover.as_ref() == Some(&id));
        ctx.hits.push(HitRect { x: px, y: REM_REPEAT_Y, w: r_pw, h: 22.0, id });
    }

    // Row 4: Remind before
    draw_txt(g, family, "Nhắc trước", INNER_X * s, REM_BEFORE_Y * s, lbl_w * s, 22.0 * s, 9.8 * s, false, pal.text_sec, ALIGN_NEAR, ALIGN_CENTER, false);
    let b_gap = 4.0;
    let b_pw = (seg_w - b_gap * 3.0) / 4.0;
    let bef_idx: u8 = match ctx.rem_before_min {
        15 => 1,
        30 => 2,
        60 => 3,
        _ => 0,
    };
    for (i, lbl) in ["Đúng giờ", "15p", "30p", "1 giờ"].iter().enumerate() {
        let px = seg_x + i as f32 * (b_pw + b_gap);
        let id = HitId::RemBefore(i as u8);
        draw_pill_choice(g, family, pal, s, px, REM_BEFORE_Y, b_pw, 22.0, lbl, bef_idx == i as u8, ctx.hover.as_ref() == Some(&id));
        ctx.hits.push(HitRect { x: px, y: REM_BEFORE_Y, w: b_pw, h: 22.0, id });
    }

    // Row 5: Note
    draw_txt(g, family, "Ghi chú", INNER_X * s, REM_NOTE_Y * s, 72.0 * s, REM_NOTE_H * s, 9.8 * s, false, pal.text_sec, ALIGN_NEAR, ALIGN_CENTER, false);
    let n_bdr = if ctx.focused_edit == ID_REM_NOTE_EDIT { pal.accent } else { pal.border };
    fill_rr(g, (INNER_X + 74.0) * s, REM_NOTE_Y * s, (INNER_W - 74.0) * s, REM_NOTE_H * s, 7.0 * s, pal.input);
    stroke_rr(g, (INNER_X + 74.0) * s, REM_NOTE_Y * s, (INNER_W - 74.0) * s, REM_NOTE_H * s, 7.0 * s, n_bdr, if ctx.focused_edit == ID_REM_NOTE_EDIT { 1.4 } else { 1.0 });

    // Row 6: Save / Cancel buttons
    let is_editing = ctx.rem_editing_id.is_some();
    let save_lbl = if is_editing { "Lưu thay đổi" } else { "+ Thêm nhắc việc" };
    let cancel_w = if is_editing { 78.0 } else { 0.0 };
    let save_w = if is_editing { INNER_W - cancel_w - 6.0 } else { INNER_W };
    draw_button(g, family, pal, s, INNER_X, REM_BTN_Y, save_w, REM_BTN_H, save_lbl, true, ctx.hover == Some(HitId::RemSave), 10.2);
    ctx.hits.push(HitRect { x: INNER_X, y: REM_BTN_Y, w: save_w, h: REM_BTN_H, id: HitId::RemSave });
    if is_editing {
        let cx = INNER_X + save_w + 6.0;
        draw_button(g, family, pal, s, cx, REM_BTN_Y, cancel_w, REM_BTN_H, "Hủy sửa", false, ctx.hover == Some(HitId::RemCancelEdit), 9.8);
        ctx.hits.push(HitRect { x: cx, y: REM_BTN_Y, w: cancel_w, h: REM_BTN_H, id: HitId::RemCancelEdit });
    }

    let st_col = match ctx.rem_status_tone {
        STATUS_SUCCESS => pal.success,
        STATUS_ERROR => pal.error,
        _ => pal.text_muted,
    };
    draw_txt(g, family, &ctx.rem_status_msg, INNER_X * s, REM_STATUS_Y * s, INNER_W * s, REM_STATUS_H * s, 9.0 * s, ctx.rem_status_tone != STATUS_INFO, st_col, ALIGN_NEAR, ALIGN_CENTER, true);

    // Card B: List of reminders
    fill_rr(g, CARD_X * s, REM_LIST_Y * s, CARD_W * s, REM_LIST_H * s, 10.0 * s, pal.card);
    stroke_rr(g, CARD_X * s, REM_LIST_Y * s, CARD_W * s, REM_LIST_H * s, 10.0 * s, pal.border_subtle, 1.0);
    draw_txt(g, family, "DANH SÁCH NHẮC VIỆC", INNER_X * s, (REM_LIST_Y + 9.0) * s, 160.0 * s, 16.0 * s, 9.5 * s, true, violet, ALIGN_NEAR, ALIGN_CENTER, false);

    let f_w = 62.0;
    let f_gap = 4.0;
    let f_start_x = INNER_X + INNER_W - (f_w * 3.0 + f_gap * 2.0);
    for (i, lbl) in ["Sắp tới", "Tất cả", "Đã xong"].iter().enumerate() {
        let px = f_start_x + i as f32 * (f_w + f_gap);
        let id = HitId::RemFilter(i as u8);
        draw_pill_choice(g, family, pal, s, px, REM_LIST_Y + 6.0, f_w, 20.0, lbl, ctx.rem_filter == i as u8, ctx.hover.as_ref() == Some(&id));
        ctx.hits.push(HitRect { x: px, y: REM_LIST_Y + 6.0, w: f_w, h: 20.0, id });
    }

    let today = today_local_date();
    let mut rows: Vec<(usize, Option<chrono::NaiveDate>, bool)> = Vec::new();
    for (i, it) in ctx.reminders.iter().enumerate() {
        let next_d = next_occurrence_date(it, today);
        let is_done = if it.repeat == ReminderRepeat::None {
            !it.completed_dates.is_empty()
        } else if let Some(nd) = next_d {
            it.is_done_on(&format_iso(nd))
        } else {
            false
        };
        let keep = match ctx.rem_filter {
            0 => !is_done && next_d.is_some(),
            2 => is_done || !it.completed_dates.is_empty(),
            _ => true,
        };
        if keep {
            rows.push((i, next_d, is_done));
        }
    }
    rows.sort_by(|a, b| {
        let ka = a.1.map(|d| d.to_string()).unwrap_or_else(|| "9999-99-99".to_string());
        let kb = b.1.map(|d| d.to_string()).unwrap_or_else(|| "9999-99-99".to_string());
        a.2.cmp(&b.2)
            .then_with(|| ka.cmp(&kb))
            .then_with(|| ctx.reminders[a.0].time_hhmm.cmp(&ctx.reminders[b.0].time_hhmm))
    });

    if rows.is_empty() {
        ctx.rem_max_scroll = 0.0;
        ctx.rem_scroll_y = 0.0;
        stroke_rr(g, INNER_X * s, REM_LIST_BODY_Y * s, INNER_W * s, REM_LIST_BODY_H * s, 8.0 * s, pal.border_subtle, 1.0);
        let empty_msg = match ctx.rem_filter {
            0 => "Chưa có nhắc việc sắp tới",
            2 => "Chưa có nhắc việc đã xong",
            _ => "Danh sách nhắc việc trống",
        };
        draw_txt(g, family, empty_msg, INNER_X * s, (REM_LIST_BODY_Y + 86.0) * s, INNER_W * s, 20.0 * s, 11.0 * s, true, pal.text_sec, ALIGN_CENTER, ALIGN_CENTER, false);
        draw_txt(g, family, "Nhập nội dung & ngày ở khung phía trên rồi bấm “+ Thêm nhắc việc”.", INNER_X * s, (REM_LIST_BODY_Y + 108.0) * s, INNER_W * s, 30.0 * s, 9.4 * s, false, pal.text_muted, ALIGN_CENTER, ALIGN_CENTER, false);
    } else {
        let row_h = 46.0;
        let row_gap = 5.0;
        let total_h = rows.len() as f32 * (row_h + row_gap) - row_gap;
        let max_scroll = (total_h - REM_LIST_BODY_H).max(0.0);
        ctx.rem_max_scroll = max_scroll;
        let scroll = ctx.rem_scroll_y.clamp(0.0, max_scroll);
        ctx.rem_scroll_y = scroll;

        let list_w = if max_scroll > 0.0 { INNER_W - 8.0 } else { INNER_W };
        let mut ry = REM_LIST_BODY_Y - scroll;
        for (idx, next_d, is_done) in rows {
            if ry + row_h < REM_LIST_BODY_Y || ry > REM_LIST_BODY_Y + REM_LIST_BODY_H {
                ry += row_h + row_gap;
                continue;
            }
            let it = &ctx.reminders[idx];
            let visible_top = ry.max(REM_LIST_BODY_Y);
            let visible_bot = (ry + row_h).min(REM_LIST_BODY_Y + REM_LIST_BODY_H);
            if visible_bot - visible_top < 14.0 {
                ry += row_h + row_gap;
                continue;
            }
            let full_vis = ry >= REM_LIST_BODY_Y && ry + row_h <= REM_LIST_BODY_Y + REM_LIST_BODY_H;
            let row_bg = if ctx.rem_editing_id.as_deref() == Some(it.id.as_str()) {
                violet_soft
            } else {
                pal.input
            };
            let row_bdr = if ctx.rem_editing_id.as_deref() == Some(it.id.as_str()) {
                violet_bdr
            } else {
                pal.border_subtle
            };
            if full_vis {
                fill_rr(g, INNER_X * s, ry * s, list_w * s, row_h * s, 7.0 * s, row_bg);
                stroke_rr(g, INNER_X * s, ry * s, list_w * s, row_h * s, 7.0 * s, row_bdr, 1.0);
            } else {
                fill_rr(g, INNER_X * s, visible_top * s, list_w * s, (visible_bot - visible_top) * s, 5.0 * s, row_bg);
            }

            if full_vis {
                // Done checkbox button
                let chk_sz = 20.0;
                let chk_x = INNER_X + 8.0;
                let chk_y = ry + (row_h - chk_sz) * 0.5;
                let chk_id = HitId::RemToggleDone(it.id.clone());
                let chk_hov = ctx.hover.as_ref() == Some(&chk_id);
                fill_rr(
                    g,
                    chk_x * s,
                    chk_y * s,
                    chk_sz * s,
                    chk_sz * s,
                    6.0 * s,
                    if is_done {
                        pal.success
                    } else if chk_hov {
                        violet_soft
                    } else {
                        pal.card
                    },
                );
                stroke_rr(
                    g,
                    chk_x * s,
                    chk_y * s,
                    chk_sz * s,
                    chk_sz * s,
                    6.0 * s,
                    if is_done {
                        pal.success
                    } else if chk_hov {
                        violet
                    } else {
                        pal.border
                    },
                    1.1,
                );
                if is_done {
                    draw_txt(g, family, "✓", chk_x * s, (chk_y - 0.5) * s, chk_sz * s, chk_sz * s, 11.5 * s, true, argb(255, 255, 255, 255), ALIGN_CENTER, ALIGN_CENTER, false);
                }
                ctx.hits.push(HitRect { x: chk_x - 2.0, y: chk_y - 2.0, w: chk_sz + 4.0, h: chk_sz + 4.0, id: chk_id });

                // Right action buttons: [Sửa] [Xóa]
                let del_w = 38.0;
                let edit_w = 38.0;
                let btn_h = 20.0;
                let del_x = INNER_X + list_w - 8.0 - del_w;
                let edit_x = del_x - 4.0 - edit_w;
                let act_y = ry + (row_h - btn_h) * 0.5;
                let edit_id = HitId::RemEdit(it.id.clone());
                let del_id = HitId::RemDelete(it.id.clone());
                draw_button(g, family, pal, s, edit_x, act_y, edit_w, btn_h, "Sửa", false, ctx.hover.as_ref() == Some(&edit_id), 9.0);
                ctx.hits.push(HitRect { x: edit_x, y: act_y, w: edit_w, h: btn_h, id: edit_id });
                draw_button(g, family, pal, s, del_x, act_y, del_w, btn_h, "Xóa", false, ctx.hover.as_ref() == Some(&del_id), 9.0);
                ctx.hits.push(HitRect { x: del_x, y: act_y, w: del_w, h: btn_h, id: del_id });

                // Title & subtitle
                let tx = chk_x + chk_sz + 9.0;
                let tw = (edit_x - tx - 6.0).max(60.0);
                let title_disp = if is_done {
                    format!("{} (Đã xong)", it.title)
                } else {
                    it.title.clone()
                };
                draw_txt(
                    g,
                    family,
                    &title_disp,
                    tx * s,
                    (ry + 6.0) * s,
                    tw * s,
                    16.0 * s,
                    10.2 * s,
                    true,
                    if is_done { pal.text_muted } else { pal.text },
                    ALIGN_NEAR,
                    ALIGN_CENTER,
                    true,
                );
                let mut meta_parts = vec![it.short_date_label()];
                if let Some(ref t) = it.time_hhmm {
                    meta_parts.push(t.clone());
                }
                if it.repeat != ReminderRepeat::None {
                    meta_parts.push(it.repeat_label().to_string());
                }
                if it.remind_before_min > 0 && it.time_hhmm.is_some() {
                    meta_parts.push(format!("Nhắc trước {}p", it.remind_before_min));
                }
                if let Some(nd) = next_d {
                    let diff = (nd - today).num_days();
                    let rel = if diff == 0 {
                        "Hôm nay".to_string()
                    } else if diff == 1 {
                        "Ngày mai".to_string()
                    } else {
                        format!("Còn {} ngày", diff)
                    };
                    meta_parts.push(rel);
                }
                let meta_col = if it.cal_type == ReminderCalType::Lunar && !is_done {
                    violet
                } else {
                    pal.text_muted
                };
                draw_txt(
                    g,
                    family,
                    &meta_parts.join(" · "),
                    tx * s,
                    (ry + 23.0) * s,
                    tw * s,
                    15.0 * s,
                    8.9 * s,
                    false,
                    meta_col,
                    ALIGN_NEAR,
                    ALIGN_CENTER,
                    true,
                );
            }
            ry += row_h + row_gap;
        }

        if max_scroll > 0.0 {
            let sb_x = INNER_X + INNER_W - 4.0;
            fill_rr(g, sb_x * s, REM_LIST_BODY_Y * s, 3.5 * s, REM_LIST_BODY_H * s, 1.8 * s, pal.track);
            let thumb_h = (REM_LIST_BODY_H * (REM_LIST_BODY_H / total_h)).max(24.0);
            let thumb_y = REM_LIST_BODY_Y + (REM_LIST_BODY_H - thumb_h) * (scroll / max_scroll);
            fill_rr(g, sb_x * s, thumb_y * s, 3.5 * s, thumb_h * s, 1.8 * s, violet);
        }
    }

    // Footer
    let close_btn_w = 68.0;
    let close_btn_x = WIN_W - 14.0 - close_btn_w;
    draw_txt(
        g,
        family,
        "Tự nhắc qua khay Windows khi bật thông báo.",
        16.0 * s,
        REM_FOOTER_Y * s,
        (close_btn_x - 24.0) * s,
        FOOTER_BTN_H * s,
        9.4 * s,
        false,
        pal.text_muted,
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
    );
    draw_button(g, family, pal, s, close_btn_x, REM_FOOTER_Y, close_btn_w, FOOTER_BTN_H, "Đóng", true, ctx.hover == Some(HitId::CloseFooter), 10.2);
    ctx.hits.push(HitRect { x: close_btn_x, y: REM_FOOTER_Y, w: close_btn_w, h: FOOTER_BTN_H, id: HitId::CloseFooter });
}

fn slider_value_in_range(logical_x: f32, start_x: f32, width: f32, min_val: u32, max_val: u32) -> u32 {
    let frac = ((logical_x - start_x - 6.5) / (width - 13.0).max(1.0)).clamp(0.0, 1.0);
    min_val + (frac * (max_val - min_val) as f32).round() as u32
}

unsafe fn apply_slider_drag(hwnd: HWND, which: u8, logical_x: f32) {
    let post_target = SETTINGS_CTX.with(|cell| {
        let Ok(mut guard) = cell.try_borrow_mut() else {
            return None;
        };
        let c = guard.as_mut()?;
        let changed = match which {
            0 => {
                let v = slider_value_in_range(logical_x, INNER_X, HALF_W, 0, 36);
                let ch = v != c.blur_radius;
                c.blur_radius = v;
                ch
            }
            1 => {
                let v = slider_value_in_range(logical_x, RIGHT_COL_X, HALF_W, 0, 85) as u8;
                let ch = v != c.tint_pct;
                c.tint_pct = v;
                ch
            }
            2 => {
                let v = slider_value_in_range(logical_x, INNER_X, HALF_W, 85, 130);
                let ch = v != c.zoom_pct;
                c.zoom_pct = v;
                ch
            }
            _ => {
                let v = slider_value_in_range(logical_x, RIGHT_COL_X, HALF_W, 10, 18) as u8;
                let ch = v != c.day_font_size;
                c.day_font_size = v;
                ch
            }
        };
        if changed { Some(c.main_hwnd) } else { None }
    });
    if let Some(mh) = post_target {
        PostMessageW(mh, WM_APP_SETTINGS_VISUAL, 0, 0);
        InvalidateRect(hwnd, null(), 0);
    }
}

unsafe fn set_ui_theme_mode(hwnd: HWND, ui_dark: bool, sync_widget_theme: bool) {
    let info = SETTINGS_CTX.with(|cell| {
        let Ok(mut g) = cell.try_borrow_mut() else {
            return None;
        };
        let c = g.as_mut()?;
        let ui_changed = c.ui_dark != ui_dark;
        c.ui_dark = ui_dark;
        if ui_changed {
            sync_edit_brush(c);
        }
        let widget_changed = if sync_widget_theme {
            let next_theme = if ui_dark { "dark" } else { "light" };
            let ch = c.theme != next_theme;
            c.theme = next_theme.to_string();
            ch
        } else {
            false
        };
        Some((
            ui_changed,
            widget_changed,
            c.main_hwnd,
            [
                c.ctrl_bundle,
                c.ctrl_url,
                c.ctrl_secret,
                c.ctrl_main_app,
                c.ctrl_rem_title,
                c.ctrl_rem_date,
                c.ctrl_rem_time,
                c.ctrl_rem_note,
            ],
        ))
    });
    if let Some((ui_changed, widget_changed, mh, edits)) = info {
        if ui_changed {
            apply_dwm_frame(hwnd, ui_dark);
            refresh_edit_controls(hwnd, &edits);
        }
        if widget_changed {
            PostMessageW(mh, WM_APP_SETTINGS_VISUAL, 0, 0);
        }
        InvalidateRect(hwnd, null(), 0);
    }
}

unsafe fn sync_main_app_from_edit(post_save: bool) {
    let info = SETTINGS_CTX.with(|cell| {
        cell.try_borrow()
            .ok()
            .and_then(|g| g.as_ref().map(|c| (c.ctrl_main_app, c.main_hwnd)))
    });
    let Some((cm, mh)) = info else {
        return;
    };
    let txt = get_window_text(cm).trim().to_string();
    let changed = SETTINGS_CTX.with(|cell| {
        if let Ok(mut g) = cell.try_borrow_mut() {
            if let Some(ref mut c) = *g {
                let ch = c.main_app_target != txt;
                c.main_app_target = txt;
                return ch;
            }
        }
        false
    });
    if post_save && changed {
        PostMessageW(mh, WM_APP_SETTINGS_VISUAL, 0, 0);
    }
}

unsafe fn pick_main_app_file(hwnd: HWND) -> Option<String> {
    let mut file_buf = vec![0u16; 1024];
    let filter = to_wide_z("QLVB PRO (*.exe;*.html;*.htm;*.lnk)\0*.exe;*.html;*.htm;*.lnk\0Tất cả (*.*)\0*.*\0");
    let title_w = to_wide_z("Chọn tệp ứng dụng QLVB PRO (.exe / .html / .lnk)");
    let mut ofn: OPENFILENAMEW = std::mem::zeroed();
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = hwnd;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.lpstrFile = file_buf.as_mut_ptr();
    ofn.nMaxFile = file_buf.len() as u32;
    ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    ofn.lpstrTitle = title_w.as_ptr();

    if GetOpenFileNameW(&mut ofn) != 0 {
        let len = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
        let path = String::from_utf16_lossy(&file_buf[..len]);
        if !path.trim().is_empty() {
            return Some(path);
        }
    }
    None
}

unsafe extern "system" fn settings_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            SETTINGS_CTX.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(ref mut ctx) = *guard {
                        render_settings_window(ctx, hdc);
                    }
                }
            });
            EndPaint(hwnd, &ps);
            0
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            // Reads standalone thread-local brush so EDIT controls are ALWAYS dark/light
            // from the very first frame — never white!
            let brush = ACTIVE_EDIT_BRUSH.with(|b| b.get()) as HBRUSH;
            if !brush.is_null() {
                let hdc = wparam as HDC;
                let bg = ACTIVE_EDIT_BG.with(|c| c.get());
                let fg = ACTIVE_EDIT_FG.with(|c| c.get());
                SetBkColor(hdc, bg);
                SetTextColor(hdc, fg);
                return brush as LRESULT;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as isize;
            let code = ((wparam >> 16) & 0xFFFF) as u32;
            if code == EN_SETFOCUS {
                let changed = SETTINGS_CTX.with(|cell| {
                    if let Ok(mut g) = cell.try_borrow_mut() {
                        if let Some(ref mut c) = *g {
                            c.focused_edit = id;
                            return true;
                        }
                    }
                    false
                });
                if changed {
                    InvalidateRect(hwnd, null(), 0);
                }
            } else if code == EN_KILLFOCUS {
                if id == ID_MAIN_APP_EDIT {
                    sync_main_app_from_edit(true);
                }
                let changed = SETTINGS_CTX.with(|cell| {
                    if let Ok(mut g) = cell.try_borrow_mut() {
                        if let Some(ref mut c) = *g {
                            if c.focused_edit == id {
                                c.focused_edit = 0;
                                return true;
                            }
                        }
                    }
                    false
                });
                if changed {
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            let mx = (lparam & 0xFFFF) as i16 as f32;
            let my = ((lparam >> 16) & 0xFFFF) as i16 as f32;

            let drag_state = SETTINGS_CTX.with(|cell| {
                cell.try_borrow().ok().and_then(|g| {
                    g.as_ref().map(|c| {
                        (
                            c.scale,
                            c.dragging_win,
                            c.dragging_slider,
                            c.drag_start_cursor,
                            c.drag_start_win,
                        )
                    })
                })
            });
            let Some((scale, dragging_win, dragging_slider, start_cur, start_win)) = drag_state else {
                return 0;
            };

            if dragging_win {
                let mut cur = POINT { x: 0, y: 0 };
                GetCursorPos(&mut cur);
                let nx = start_win.x + (cur.x - start_cur.x);
                let ny = start_win.y + (cur.y - start_cur.y);
                SetWindowPos(hwnd, null_mut(), nx, ny, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
                return 0;
            }

            if let Some(which) = dragging_slider {
                apply_slider_drag(hwnd, which, mx / scale);
                return 0;
            }

            let lx = mx / scale;
            let ly = my / scale;
            let need_redraw = SETTINGS_CTX.with(|cell| {
                let Ok(mut guard) = cell.try_borrow_mut() else {
                    return false;
                };
                let Some(ref mut c) = *guard else {
                    return false;
                };
                if !c.tracking_leave {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut tme);
                    c.tracking_leave = true;
                }
                let next_hover = c
                    .hits
                    .iter()
                    .rev()
                    .find(|r| r.contains(lx, ly))
                    .map(|r| r.id.clone());
                if next_hover != c.hover {
                    c.hover = next_hover;
                    true
                } else {
                    false
                }
            });
            if need_redraw {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            let need_redraw = SETTINGS_CTX.with(|cell| {
                let Ok(mut guard) = cell.try_borrow_mut() else {
                    return false;
                };
                let Some(ref mut c) = *guard else {
                    return false;
                };
                c.tracking_leave = false;
                c.hover.take().is_some()
            });
            if need_redraw {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_LBUTTONDOWN => {
            let mx = (lparam & 0xFFFF) as i16 as f32;
            let my = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            let hit = SETTINGS_CTX.with(|cell| {
                let Ok(guard) = cell.try_borrow() else {
                    return None;
                };
                let c = guard.as_ref()?;
                let lx = mx / c.scale;
                let ly = my / c.scale;
                let id = c.hits.iter().rev().find(|r| r.contains(lx, ly)).map(|r| r.id.clone());
                id.map(|i| (i, lx))
            });
            let Some((id, lx)) = hit else {
                return 0;
            };

            match id {
                HitId::DragHeader => {
                    let mut cur = POINT { x: 0, y: 0 };
                    GetCursorPos(&mut cur);
                    let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                    GetWindowRect(hwnd, &mut rc);
                    SETTINGS_CTX.with(|cell| {
                        if let Ok(mut g) = cell.try_borrow_mut() {
                            if let Some(ref mut c) = *g {
                                c.dragging_win = true;
                                c.drag_start_cursor = cur;
                                c.drag_start_win = POINT { x: rc.left, y: rc.top };
                            }
                        }
                    });
                    SetCapture(hwnd);
                }
                HitId::TabSettings => {
                    let changed = SETTINGS_CTX.with(|cell| {
                        let Ok(mut g) = cell.try_borrow_mut() else {
                            return false;
                        };
                        let Some(ref mut c) = *g else {
                            return false;
                        };
                        if c.active_tab == 0 {
                            return false;
                        }
                        c.active_tab = 0;
                        c.focused_edit = 0;
                        true
                    });
                    if changed {
                        sync_settings_layout(hwnd);
                    }
                }
                HitId::TabReminders => {
                    let changed = SETTINGS_CTX.with(|cell| {
                        let Ok(mut g) = cell.try_borrow_mut() else {
                            return false;
                        };
                        let Some(ref mut c) = *g else {
                            return false;
                        };
                        if c.active_tab == 1 {
                            return false;
                        }
                        c.active_tab = 1;
                        c.focused_edit = 0;
                        c.reminders = load_reminders();
                        true
                    });
                    if changed {
                        sync_settings_layout(hwnd);
                    }
                }
                HitId::ThemeMoon => {
                    set_ui_theme_mode(hwnd, true, true);
                }
                HitId::ThemeSun => {
                    set_ui_theme_mode(hwnd, false, true);
                }
                HitId::CloseHeader | HitId::CloseFooter => {
                    sync_main_app_from_edit(true);
                    DestroyWindow(hwnd);
                }
                HitId::ToggleSyncSection => {
                    let changed = SETTINGS_CTX.with(|cell| {
                        let Ok(mut guard) = cell.try_borrow_mut() else {
                            return false;
                        };
                        let Some(ref mut c) = *guard else {
                            return false;
                        };
                        c.sync_expanded = !c.sync_expanded;
                        if !c.sync_expanded
                            && matches!(
                                c.focused_edit,
                                ID_BUNDLE_EDIT | ID_URL_EDIT | ID_SECRET_EDIT
                            )
                        {
                            c.focused_edit = 0;
                        }
                        true
                    });
                    if changed {
                        sync_settings_layout(hwnd);
                    }
                }
                HitId::ApplyBundle => {
                    let ctrl_bundle = SETTINGS_CTX.with(|cell| {
                        cell.try_borrow().ok().and_then(|g| g.as_ref().map(|c| c.ctrl_bundle))
                    });
                    let Some(cb) = ctrl_bundle else {
                        return 0;
                    };
                    let raw = get_window_text(cb);
                    match decode_quick_bundle(&raw) {
                        Ok(decoded) => {
                            let handles = SETTINGS_CTX.with(|cell| {
                                let Ok(mut guard) = cell.try_borrow_mut() else {
                                    return None;
                                };
                                let c = guard.as_mut()?;
                                c.web_app_url = decoded.web_app_url.clone();
                                c.secret = decoded.secret.clone();
                                c.status_msg = "Đã giải mã! Đang tải dữ liệu Google Sheets...".to_string();
                                c.status_tone = STATUS_SUCCESS;
                                Some((c.main_hwnd, c.ctrl_url, c.ctrl_secret, c.ctrl_bundle, c.ctrl_main_app))
                            });
                            if let Some((mh, cu, cs, cb, cm)) = handles {
                                set_text(cu, &decoded.web_app_url);
                                set_text(cs, &decoded.secret);
                                set_text(cb, "");
                                refresh_edit_controls(hwnd, &[cb, cu, cs, cm]);
                                PostMessageW(mh, WM_APP_SETTINGS_SYNC, 0, 0);
                            }
                        }
                        Err(e) => {
                            update_status_inline(&e, STATUS_ERROR);
                        }
                    }
                }
                HitId::ToggleSecret => {
                    let info = SETTINGS_CTX.with(|cell| {
                        let Ok(mut guard) = cell.try_borrow_mut() else {
                            return None;
                        };
                        let c = guard.as_mut()?;
                        c.secret_hidden = !c.secret_hidden;
                        Some((c.secret_hidden, c.ctrl_secret))
                    });
                    if let Some((hidden, cs)) = info {
                        SendMessageW(cs, EM_SETPASSWORDCHAR, if hidden { '*' as WPARAM } else { 0 }, 0);
                        InvalidateRect(cs, null(), 1);
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                HitId::SaveSync => {
                    let ctrls = SETTINGS_CTX.with(|cell| {
                        cell.try_borrow()
                            .ok()
                            .and_then(|g| g.as_ref().map(|c| (c.ctrl_url, c.ctrl_secret, c.main_hwnd)))
                    });
                    let Some((cu, cs, mh)) = ctrls else {
                        return 0;
                    };
                    let url = get_window_text(cu).trim().to_string();
                    let sec = get_window_text(cs).trim().to_string();
                    if !is_valid_apps_script_url(&url) {
                        update_status_inline(
                            "URL Apps Script phải có dạng https://script.google.com/macros/s/.../exec",
                            STATUS_ERROR,
                        );
                        return 0;
                    }
                    if sec.is_empty() {
                        update_status_inline("Vui lòng nhập Mã bí mật (SYNC_SECRET).", STATUS_ERROR);
                        return 0;
                    }
                    let ok = SETTINGS_CTX.with(|cell| {
                        if let Ok(mut g) = cell.try_borrow_mut() {
                            if let Some(ref mut c) = *g {
                                c.web_app_url = url;
                                c.secret = sec;
                                c.status_msg = "Đang đồng bộ từ Google Sheets...".to_string();
                                c.status_tone = STATUS_INFO;
                                return true;
                            }
                        }
                        false
                    });
                    if ok {
                        InvalidateRect(hwnd, null(), 0);
                        PostMessageW(mh, WM_APP_SETTINGS_SYNC, 0, 0);
                    }
                }
                HitId::BlurMode(idx) => {
                    let mode = match idx {
                        1 => "dwm_blur",
                        2 => "acrylic",
                        _ => "wallpaper",
                    };
                    let mh = SETTINGS_CTX.with(|cell| {
                        let Ok(mut g) = cell.try_borrow_mut() else {
                            return None;
                        };
                        let c = g.as_mut()?;
                        c.blur_mode = mode.to_string();
                        Some(c.main_hwnd)
                    });
                    if let Some(mh) = mh {
                        PostMessageW(mh, WM_APP_SETTINGS_VISUAL, 0, 0);
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                HitId::Theme(idx) => {
                    match idx {
                        0 => set_ui_theme_mode(hwnd, true, true),
                        1 => set_ui_theme_mode(hwnd, false, true),
                        _ => {
                            let mh = SETTINGS_CTX.with(|cell| {
                                let Ok(mut g) = cell.try_borrow_mut() else {
                                    return None;
                                };
                                let c = g.as_mut()?;
                                c.theme = "clear".to_string();
                                Some(c.main_hwnd)
                            });
                            if let Some(mh) = mh {
                                PostMessageW(mh, WM_APP_SETTINGS_VISUAL, 0, 0);
                                InvalidateRect(hwnd, null(), 0);
                            }
                        }
                    }
                }
                HitId::SliderBlur => {
                    SETTINGS_CTX.with(|cell| {
                        if let Ok(mut g) = cell.try_borrow_mut() {
                            if let Some(ref mut c) = *g {
                                c.dragging_slider = Some(0);
                            }
                        }
                    });
                    SetCapture(hwnd);
                    apply_slider_drag(hwnd, 0, lx);
                }
                HitId::SliderTint => {
                    SETTINGS_CTX.with(|cell| {
                        if let Ok(mut g) = cell.try_borrow_mut() {
                            if let Some(ref mut c) = *g {
                                c.dragging_slider = Some(1);
                            }
                        }
                    });
                    SetCapture(hwnd);
                    apply_slider_drag(hwnd, 1, lx);
                }
                HitId::SliderZoom => {
                    SETTINGS_CTX.with(|cell| {
                        if let Ok(mut g) = cell.try_borrow_mut() {
                            if let Some(ref mut c) = *g {
                                c.dragging_slider = Some(2);
                            }
                        }
                    });
                    SetCapture(hwnd);
                    apply_slider_drag(hwnd, 2, lx);
                }
                HitId::SliderDaySize => {
                    SETTINGS_CTX.with(|cell| {
                        if let Ok(mut g) = cell.try_borrow_mut() {
                            if let Some(ref mut c) = *g {
                                c.dragging_slider = Some(3);
                            }
                        }
                    });
                    SetCapture(hwnd);
                    apply_slider_drag(hwnd, 3, lx);
                }
                HitId::DayWeight(idx) => {
                    let wt: u32 = match idx {
                        0 => 300,
                        1 => 400,
                        2 => 500,
                        3 => 600,
                        _ => 700,
                    };
                    let mh = SETTINGS_CTX.with(|cell| {
                        let Ok(mut g) = cell.try_borrow_mut() else {
                            return None;
                        };
                        let c = g.as_mut()?;
                        c.day_font_weight = wt;
                        Some(c.main_hwnd)
                    });
                    if let Some(mh) = mh {
                        PostMessageW(mh, WM_APP_SETTINGS_VISUAL, 0, 0);
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                HitId::ToggleLunar => {
                    let mh = SETTINGS_CTX.with(|cell| {
                        let Ok(mut g) = cell.try_borrow_mut() else {
                            return None;
                        };
                        let c = g.as_mut()?;
                        c.show_lunar = !c.show_lunar;
                        Some(c.main_hwnd)
                    });
                    if let Some(mh) = mh {
                        PostMessageW(mh, WM_APP_SETTINGS_VISUAL, 0, 0);
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                HitId::BrowseMainApp => {
                    if let Some(path) = pick_main_app_file(hwnd) {
                        let handles = SETTINGS_CTX.with(|cell| {
                            let Ok(mut g) = cell.try_borrow_mut() else {
                                return None;
                            };
                            let c = g.as_mut()?;
                            c.main_app_target = path.clone();
                            c.status_msg = "Đã lưu đường dẫn ứng dụng QLVB PRO.".to_string();
                            c.status_tone = STATUS_SUCCESS;
                            Some((c.ctrl_main_app, c.main_hwnd))
                        });
                        if let Some((cm, mh)) = handles {
                            set_text(cm, &path);
                            InvalidateRect(cm, null(), 1);
                            PostMessageW(mh, WM_APP_SETTINGS_VISUAL, 0, 0);
                            InvalidateRect(hwnd, null(), 0);
                        }
                    }
                }
                HitId::TestMainApp => {
                    sync_main_app_from_edit(true);
                    let mh = SETTINGS_CTX.with(|cell| {
                        cell.try_borrow().ok().and_then(|g| g.as_ref().map(|c| c.main_hwnd))
                    });
                    if let Some(mh) = mh {
                        PostMessageW(mh, WM_APP_SETTINGS_OPEN_APP, 0, 0);
                    }
                }
                HitId::Interval(idx) => {
                    let mins = match idx {
                        0 => 5,
                        2 => 15,
                        3 => 30,
                        4 => 60,
                        5 => 1440,
                        _ => 10,
                    };
                    let mh = SETTINGS_CTX.with(|cell| {
                        let Ok(mut g) = cell.try_borrow_mut() else {
                            return None;
                        };
                        let c = g.as_mut()?;
                        c.sync_interval_min = mins;
                        Some(c.main_hwnd)
                    });
                    if let Some(mh) = mh {
                        PostMessageW(mh, WM_APP_SETTINGS_INTERVAL, 0, 0);
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                HitId::AutoCollapseSec(idx) => {
                    let secs: u32 = match idx {
                        0 => 15,
                        1 => 30,
                        3 => 60,
                        4 => 0,
                        _ => 45,
                    };
                    let mh = SETTINGS_CTX.with(|cell| {
                        let Ok(mut g) = cell.try_borrow_mut() else {
                            return None;
                        };
                        let c = g.as_mut()?;
                        c.auto_collapse_sec = secs;
                        Some(c.main_hwnd)
                    });
                    if let Some(mh) = mh {
                        PostMessageW(mh, WM_APP_SETTINGS_VISUAL, 0, 0);
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                HitId::ToggleNotify => {
                    let mh = SETTINGS_CTX.with(|cell| {
                        let Ok(mut g) = cell.try_borrow_mut() else {
                            return None;
                        };
                        let c = g.as_mut()?;
                        c.notify_enabled = !c.notify_enabled;
                        Some(c.main_hwnd)
                    });
                    if let Some(mh) = mh {
                        PostMessageW(mh, WM_APP_SETTINGS_VISUAL, 0, 0);
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                HitId::ToggleAutostart => {
                    let want = SETTINGS_CTX.with(|cell| {
                        cell.try_borrow()
                            .ok()
                            .and_then(|g| g.as_ref().map(|c| !c.autostart_enabled))
                    });
                    if let Some(want) = want {
                        match set_autostart_enabled(want) {
                            Ok(()) => {
                                SETTINGS_CTX.with(|cell| {
                                    if let Ok(mut g) = cell.try_borrow_mut() {
                                        if let Some(ref mut c) = *g {
                                            c.autostart_enabled = want;
                                            c.status_msg = if want {
                                                "Đã bật tự khởi động cùng Windows.".to_string()
                                            } else {
                                                "Đã tắt tự khởi động cùng Windows.".to_string()
                                            };
                                            c.status_tone = STATUS_SUCCESS;
                                        }
                                    }
                                });
                                InvalidateRect(hwnd, null(), 0);
                            }
                            Err(e) => {
                                update_status_inline(&format!("Lỗi khởi động cùng Windows: {}", e), STATUS_ERROR);
                            }
                        }
                    }
                }
                HitId::ToggleLocked => {
                    let mh = SETTINGS_CTX.with(|cell| {
                        let Ok(mut g) = cell.try_borrow_mut() else {
                            return None;
                        };
                        let c = g.as_mut()?;
                        c.locked = !c.locked;
                        Some(c.main_hwnd)
                    });
                    if let Some(mh) = mh {
                        PostMessageW(mh, WM_APP_SETTINGS_VISUAL, 0, 0);
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                HitId::ResetPos => {
                    let mh = SETTINGS_CTX.with(|cell| {
                        cell.try_borrow().ok().and_then(|g| g.as_ref().map(|c| c.main_hwnd))
                    });
                    if let Some(mh) = mh {
                        PostMessageW(mh, WM_APP_SETTINGS_RESET_POS, 0, 0);
                        update_status_inline("Đã đưa lịch về góc phải phía trên màn hình.", STATUS_SUCCESS);
                    }
                }
                HitId::RemCalType(idx) => {
                    SETTINGS_CTX.with(|cell| {
                        if let Ok(mut g) = cell.try_borrow_mut() {
                            if let Some(ref mut c) = *g {
                                c.rem_cal_type = if idx == 1 {
                                    ReminderCalType::Lunar
                                } else {
                                    ReminderCalType::Solar
                                };
                            }
                        }
                    });
                    InvalidateRect(hwnd, null(), 0);
                }
                HitId::RemRepeat(idx) => {
                    SETTINGS_CTX.with(|cell| {
                        if let Ok(mut g) = cell.try_borrow_mut() {
                            if let Some(ref mut c) = *g {
                                c.rem_repeat = match idx {
                                    1 => ReminderRepeat::Monthly,
                                    2 => ReminderRepeat::Yearly,
                                    _ => ReminderRepeat::None,
                                };
                            }
                        }
                    });
                    InvalidateRect(hwnd, null(), 0);
                }
                HitId::RemBefore(idx) => {
                    SETTINGS_CTX.with(|cell| {
                        if let Ok(mut g) = cell.try_borrow_mut() {
                            if let Some(ref mut c) = *g {
                                c.rem_before_min = match idx {
                                    1 => 15,
                                    2 => 30,
                                    3 => 60,
                                    _ => 0,
                                };
                            }
                        }
                    });
                    InvalidateRect(hwnd, null(), 0);
                }
                HitId::RemFilter(idx) => {
                    SETTINGS_CTX.with(|cell| {
                        if let Ok(mut g) = cell.try_borrow_mut() {
                            if let Some(ref mut c) = *g {
                                c.rem_filter = idx.min(2);
                                c.rem_scroll_y = 0.0;
                            }
                        }
                    });
                    InvalidateRect(hwnd, null(), 0);
                }
                HitId::RemCancelEdit => {
                    let ctrls = SETTINGS_CTX.with(|cell| {
                        let Ok(mut g) = cell.try_borrow_mut() else {
                            return None;
                        };
                        let c = g.as_mut()?;
                        c.rem_editing_id = None;
                        c.rem_status_msg = "Đã hủy sửa.".to_string();
                        c.rem_status_tone = STATUS_INFO;
                        Some((c.ctrl_rem_title, c.ctrl_rem_time, c.ctrl_rem_note))
                    });
                    if let Some((ct, ctm, cn)) = ctrls {
                        set_text(ct, "");
                        set_text(ctm, "");
                        set_text(cn, "");
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                HitId::RemSave => {
                    let snapshot = SETTINGS_CTX.with(|cell| {
                        cell.try_borrow().ok().and_then(|g| {
                            g.as_ref().map(|c| {
                                (
                                    c.main_hwnd,
                                    c.rem_editing_id.clone(),
                                    c.rem_cal_type,
                                    c.rem_repeat,
                                    c.rem_before_min,
                                    c.ctrl_rem_title,
                                    c.ctrl_rem_date,
                                    c.ctrl_rem_time,
                                    c.ctrl_rem_note,
                                )
                            })
                        })
                    });
                    let Some((mh, edit_id, cal_type, repeat, before_min, ct, cd, ctm, cn)) = snapshot else {
                        return 0;
                    };
                    let title = get_window_text(ct).trim().to_string();
                    if title.is_empty() {
                        SETTINGS_CTX.with(|cell| {
                            if let Ok(mut g) = cell.try_borrow_mut() {
                                if let Some(ref mut c) = *g {
                                    c.rem_status_msg = "Vui lòng nhập nội dung nhắc việc.".to_string();
                                    c.rem_status_tone = STATUS_ERROR;
                                }
                            }
                        });
                        InvalidateRect(hwnd, null(), 0);
                        return 0;
                    }
                    let raw_date = get_window_text(cd);
                    let raw_time = get_window_text(ctm);
                    let note = get_window_text(cn).trim().to_string();
                    let parsed_date = parse_date_input(&raw_date, cal_type, repeat);
                    let parsed_time = parse_time_input(&raw_time);
                    match (parsed_date, parsed_time) {
                        (Ok((day, month, year)), Ok(time_hhmm)) => {
                            let saved = SETTINGS_CTX.with(|cell| {
                                let Ok(mut g) = cell.try_borrow_mut() else {
                                    return Err("Không truy cập được trạng thái cài đặt.".to_string());
                                };
                                let Some(ref mut c) = *g else {
                                    return Err("Cửa sổ cài đặt đã đóng.".to_string());
                                };
                                let is_edit = edit_id.is_some();
                                if let Some(ref eid) = edit_id {
                                    if let Some(existing) = c.reminders.iter_mut().find(|r| r.id == *eid) {
                                        existing.title = title.clone();
                                        existing.cal_type = cal_type;
                                        existing.day = day;
                                        existing.month = month;
                                        existing.year = year;
                                        existing.time_hhmm = time_hhmm.clone();
                                        existing.repeat = repeat;
                                        existing.remind_before_min = before_min;
                                        existing.note = note.clone();
                                        existing.last_notified_key = None;
                                    }
                                } else {
                                    c.reminders.push(ReminderItem {
                                        id: generate_reminder_id(),
                                        title: title.clone(),
                                        cal_type,
                                        day,
                                        month,
                                        year,
                                        time_hhmm,
                                        repeat,
                                        remind_before_min: before_min,
                                        note,
                                        completed_dates: Vec::new(),
                                        last_notified_key: None,
                                    });
                                }
                                save_reminders(&c.reminders)?;
                                c.rem_editing_id = None;
                                c.rem_status_msg = if is_edit {
                                    "Đã cập nhật nhắc việc.".to_string()
                                } else {
                                    "Đã thêm nhắc việc mới!".to_string()
                                };
                                c.rem_status_tone = STATUS_SUCCESS;
                                Ok(())
                            });
                            if saved.is_ok() {
                                set_text(ct, "");
                                set_text(ctm, "");
                                set_text(cn, "");
                                PostMessageW(mh, WM_APP_SETTINGS_REMINDERS, 0, 0);
                            } else if let Err(err) = saved {
                                SETTINGS_CTX.with(|cell| {
                                    if let Ok(mut g) = cell.try_borrow_mut() {
                                        if let Some(ref mut c) = *g {
                                            c.rem_status_msg = err;
                                            c.rem_status_tone = STATUS_ERROR;
                                        }
                                    }
                                });
                            }
                        }
                        (Err(err), _) | (_, Err(err)) => {
                            SETTINGS_CTX.with(|cell| {
                                if let Ok(mut g) = cell.try_borrow_mut() {
                                    if let Some(ref mut c) = *g {
                                        c.rem_status_msg = err;
                                        c.rem_status_tone = STATUS_ERROR;
                                    }
                                }
                            });
                        }
                    }
                    InvalidateRect(hwnd, null(), 0);
                }
                HitId::RemToggleDone(ref rid) => {
                    let mh = SETTINGS_CTX.with(|cell| {
                        let Ok(mut g) = cell.try_borrow_mut() else {
                            return None;
                        };
                        let c = g.as_mut()?;
                        let today = today_local_date();
                        if let Some(it) = c.reminders.iter_mut().find(|r| r.id == *rid) {
                            let target_iso = next_occurrence_date(it, today)
                                .map(format_iso)
                                .unwrap_or_else(today_iso);
                            it.toggle_done_on(&target_iso);
                            let _ = save_reminders(&c.reminders);
                            return Some(c.main_hwnd);
                        }
                        None
                    });
                    if let Some(mh) = mh {
                        PostMessageW(mh, WM_APP_SETTINGS_REMINDERS, 0, 0);
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                HitId::RemEdit(ref rid) => {
                    let loaded = SETTINGS_CTX.with(|cell| {
                        let Ok(mut g) = cell.try_borrow_mut() else {
                            return None;
                        };
                        let c = g.as_mut()?;
                        let it = c.reminders.iter().find(|r| r.id == *rid)?.clone();
                        c.rem_editing_id = Some(it.id.clone());
                        c.rem_cal_type = it.cal_type;
                        c.rem_repeat = it.repeat;
                        c.rem_before_min = it.remind_before_min;
                        c.rem_status_msg = format!("Đang sửa: {}", it.title);
                        c.rem_status_tone = STATUS_INFO;
                        let date_txt = if let Some(y) = it.year {
                            format!("{:02}/{:02}/{:04}", it.day, it.month, y)
                        } else if it.repeat == ReminderRepeat::Monthly {
                            format!("{:02}", it.day)
                        } else {
                            format!("{:02}/{:02}", it.day, it.month)
                        };
                        Some((
                            c.ctrl_rem_title,
                            c.ctrl_rem_date,
                            c.ctrl_rem_time,
                            c.ctrl_rem_note,
                            it.title,
                            date_txt,
                            it.time_hhmm.unwrap_or_default(),
                            it.note,
                        ))
                    });
                    if let Some((ct, cd, ctm, cn, title, date_txt, time_txt, note)) = loaded {
                        set_text(ct, &title);
                        set_text(cd, &date_txt);
                        set_text(ctm, &time_txt);
                        set_text(cn, &note);
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                HitId::RemDelete(ref rid) => {
                    let mh = SETTINGS_CTX.with(|cell| {
                        let Ok(mut g) = cell.try_borrow_mut() else {
                            return None;
                        };
                        let c = g.as_mut()?;
                        let before = c.reminders.len();
                        c.reminders.retain(|r| r.id != *rid);
                        if c.reminders.len() != before {
                            if c.rem_editing_id.as_deref() == Some(rid.as_str()) {
                                c.rem_editing_id = None;
                            }
                            let _ = save_reminders(&c.reminders);
                            c.rem_status_msg = "Đã xóa nhắc việc.".to_string();
                            c.rem_status_tone = STATUS_SUCCESS;
                            return Some(c.main_hwnd);
                        }
                        None
                    });
                    if let Some(mh) = mh {
                        PostMessageW(mh, WM_APP_SETTINGS_REMINDERS, 0, 0);
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as i16 as f32;
            let need_redraw = SETTINGS_CTX.with(|cell| {
                let Ok(mut g) = cell.try_borrow_mut() else {
                    return false;
                };
                let Some(ref mut c) = *g else {
                    return false;
                };
                if c.active_tab == 1 && c.rem_max_scroll > 0.0 {
                    c.rem_scroll_y = (c.rem_scroll_y - delta * 0.25).clamp(0.0, c.rem_max_scroll);
                    return true;
                }
                false
            });
            if need_redraw {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_LBUTTONUP => {
            let had_drag = SETTINGS_CTX.with(|cell| {
                let Ok(mut g) = cell.try_borrow_mut() else {
                    return false;
                };
                let Some(ref mut c) = *g else {
                    return false;
                };
                let d = c.dragging_win || c.dragging_slider.is_some();
                c.dragging_win = false;
                c.dragging_slider = None;
                d
            });
            if had_drag {
                ReleaseCapture();
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_KEYDOWN => {
            if wparam == VK_ESCAPE {
                sync_main_app_from_edit(true);
                DestroyWindow(hwnd);
            }
            0
        }
        WM_CLOSE => {
            sync_main_app_from_edit(true);
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            ACTIVE_EDIT_BRUSH.with(|b| b.set(0));
            let taken = SETTINGS_CTX.with(|cell| cell.try_borrow_mut().ok().and_then(|mut g| g.take()));
            if let Some(ctx) = taken {
                if !ctx.edit_font.is_null() {
                    DeleteObject(ctx.edit_font as _);
                }
                if !ctx.edit_brush.is_null() {
                    DeleteObject(ctx.edit_brush as _);
                }
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
