use crate::desktop_pin::{is_autostart_enabled, set_autostart_enabled};
use crate::sync::{decode_quick_bundle, is_valid_apps_script_url, resolve_data_dir, WidgetConfig};
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, EndPaint, FillRect,
    InvalidateRect, RoundRect, SelectObject, SetBkColor, SetBkMode, SetTextColor, HBRUSH, HDC,
    HFONT, HPEN, PAINTSTRUCT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    InitCommonControlsEx, ICC_BAR_CLASSES, INITCOMMONCONTROLSEX, TBM_SETPOS, TBM_SETRANGE,
    TRACKBAR_CLASSW,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect,
    GetSystemMetrics, GetWindowTextLengthW, GetWindowTextW, LoadCursorW, LoadIconW, PostMessageW,
    RegisterClassW, SendMessageW, SetForegroundWindow, SetWindowTextW, ShowWindow, BM_GETCHECK,
    BM_SETCHECK, CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, ES_AUTOHSCROLL, ES_MULTILINE,
    ES_PASSWORD, IDC_ARROW, SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, WM_APP, WM_CLOSE, WM_COMMAND,
    WM_DESTROY, WM_HSCROLL, WM_PAINT, WM_SETFONT, WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD,
    WS_CLIPCHILDREN, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

pub const WM_APP_SETTINGS_VISUAL: u32 = WM_APP + 10;
pub const WM_APP_SETTINGS_SYNC: u32 = WM_APP + 11;
pub const WM_APP_SETTINGS_RESET_POS: u32 = WM_APP + 12;
pub const WM_APP_SETTINGS_INTERVAL: u32 = WM_APP + 13;

const ID_BUNDLE_EDIT: isize = 101;
const ID_BTN_APPLY_BUNDLE: isize = 102;
const ID_URL_EDIT: isize = 103;
const ID_SECRET_EDIT: isize = 104;
const ID_BTN_TOGGLE_SECRET: isize = 105;
const ID_BTN_SAVE_SYNC: isize = 106;
const ID_COMBO_BLUR_MODE: isize = 107;
const ID_COMBO_THEME: isize = 108;
const ID_SLIDER_BLUR: isize = 109;
const ID_LBL_BLUR_VAL: isize = 110;
const ID_SLIDER_TINT: isize = 111;
const ID_LBL_TINT_VAL: isize = 112;
const ID_COMBO_INTERVAL: isize = 113;
const ID_CHK_NOTIFY: isize = 114;
const ID_CHK_AUTOSTART: isize = 115;
const ID_CHK_LOCKED: isize = 116;
const ID_BTN_RESET_POS: isize = 117;
const ID_LBL_STATUS: isize = 118;
const ID_BTN_CLOSE: isize = 119;
const ID_LBL_META: isize = 120;
const ID_LBL_SEC_1: isize = 121;
const ID_LBL_SEC_2: isize = 122;
const ID_LBL_SEC_3: isize = 123;
const ID_LBL_HEADER_TITLE: isize = 124;
const ID_LBL_HEADER_SUB: isize = 125;

const BS_AUTOCHECKBOX: u32 = 0x0003;
const CBS_DROPDOWNLIST: u32 = 0x0003;
const CBN_SELCHANGE: u32 = 1;
const ES_AUTOVSCROLL: u32 = 0x0040;
const EM_SETLIMITTEXT: u32 = 0x00C5;
const EM_SETPASSWORDCHAR: u32 = 0x00CC;
const TBM_GETPOS: u32 = 0x0400; // WM_USER
const BST_CHECKED: usize = 1;
const BST_UNCHECKED: usize = 0;

const WM_ERASEBKGND: u32 = 0x0014;
const WM_SETICON: u32 = 0x0080;
const WM_CTLCOLORBTN: u32 = 0x0135;
const WM_CTLCOLORSTATIC: u32 = 0x0138;
const ICON_SMALL: usize = 0;
const ICON_BIG: usize = 1;
const BK_TRANSPARENT: i32 = 1;
const PEN_SOLID: i32 = 0;

const STATUS_INFO: u8 = 0;
const STATUS_SUCCESS: u8 = 1;
const STATUS_ERROR: u8 = 2;

const CLIENT_LOGICAL_W: f32 = 436.0;
const CLIENT_LOGICAL_H: f32 = 668.0;

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

const COLOR_BG: COLORREF = rgb(241, 245, 249); // #F1F5F9
const COLOR_CARD: COLORREF = rgb(255, 255, 255); // #FFFFFF
const COLOR_CARD_BORDER: COLORREF = rgb(203, 213, 225); // #CBD5E1
const COLOR_HEADER: COLORREF = rgb(15, 23, 42); // #0F172A
const COLOR_HEADER_ACCENT: COLORREF = rgb(14, 165, 233); // #0EA5E9
const COLOR_HEADER_TEXT: COLORREF = rgb(248, 250, 252); // #F8FAFC
const COLOR_HEADER_SUB: COLORREF = rgb(148, 163, 184); // #94A3B8
const COLOR_TEXT_PRIMARY: COLORREF = rgb(15, 23, 42); // #0F172A
const COLOR_TEXT_BODY: COLORREF = rgb(51, 65, 85); // #334155
const COLOR_TEXT_MUTED: COLORREF = rgb(100, 116, 139); // #64748B
const COLOR_ACCENT: COLORREF = rgb(2, 132, 199); // #0284C7
const COLOR_SUCCESS: COLORREF = rgb(5, 150, 105); // #059669
const COLOR_ERROR: COLORREF = rgb(220, 38, 38); // #DC2626

struct SettingsCtx {
    hwnd: HWND,
    main_hwnd: HWND,
    scale: f32,
    font: HFONT,
    font_bold: HFONT,
    font_title: HFONT,
    font_small: HFONT,
    bg_brush: HBRUSH,
    card_brush: HBRUSH,
    header_brush: HBRUSH,
    accent_brush: HBRUSH,
    border_pen: HPEN,
    secret_hidden: bool,
    status_tone: u8,
    blur_mode: String,
    theme: String,
    blur_radius: u32,
    tint_pct: u8,
    sync_interval_min: u32,
    notify_enabled: bool,
    locked: bool,
    web_app_url: String,
    secret: String,
    ctrl_bundle: HWND,
    ctrl_url: HWND,
    ctrl_secret: HWND,
    ctrl_toggle_secret: HWND,
    ctrl_blur_mode: HWND,
    ctrl_theme: HWND,
    ctrl_slider_blur: HWND,
    ctrl_lbl_blur_val: HWND,
    ctrl_slider_tint: HWND,
    ctrl_lbl_tint_val: HWND,
    ctrl_interval: HWND,
    ctrl_chk_notify: HWND,
    ctrl_chk_autostart: HWND,
    ctrl_chk_locked: HWND,
    ctrl_status: HWND,
    ctrl_meta: HWND,
}

thread_local! {
    static SETTINGS_CTX: RefCell<Option<SettingsCtx>> = const { RefCell::new(None) };
    static CLASS_REGISTERED: RefCell<bool> = const { RefCell::new(false) };
}

fn to_wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn sx(val: f32, scale: f32) -> i32 {
    (val * scale).round() as i32
}

unsafe fn make_font(logical_px: f32, scale: f32, weight: i32) -> HFONT {
    let face = to_wide_z("Segoe UI");
    let px = -(logical_px * scale).round().max(9.0) as i32;
    CreateFontW(
        px,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        1, // DEFAULT_CHARSET
        0,
        0,
        5, // CLEARTYPE_QUALITY
        0,
        face.as_ptr(),
    )
}

unsafe fn set_font(hwnd: HWND, font: HFONT) {
    if !hwnd.is_null() && !font.is_null() {
        SendMessageW(hwnd, WM_SETFONT, font as WPARAM, 1);
    }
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

unsafe fn create_ctrl(
    hinst: HINSTANCE,
    parent: HWND,
    class: &str,
    text: &str,
    style: u32,
    ex_style: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    id: isize,
    font: HFONT,
) -> HWND {
    let c = to_wide_z(class);
    let t = to_wide_z(text);
    let hwnd = CreateWindowExW(
        ex_style,
        c.as_ptr(),
        t.as_ptr(),
        style | WS_CHILD | WS_VISIBLE,
        x,
        y,
        w,
        h,
        parent,
        id as HWND,
        hinst,
        null(),
    );
    set_font(hwnd, font);
    hwnd
}

pub fn take_pending_visual_patch() -> Option<(String, String, u32, u8, bool, bool)> {
    SETTINGS_CTX.with(|cell| {
        let Ok(guard) = cell.try_borrow() else {
            return None;
        };
        guard.as_ref().map(|c| {
            (
                c.blur_mode.clone(),
                c.theme.clone(),
                c.blur_radius,
                c.tint_pct,
                c.notify_enabled,
                c.locked,
            )
        })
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

fn update_status_inline(msg: &str, tone: u8) {
    let status_hwnd = SETTINGS_CTX.with(|cell| {
        let Ok(mut guard) = cell.try_borrow_mut() else {
            return None;
        };
        if let Some(ref mut c) = *guard {
            c.status_tone = tone;
            Some(c.ctrl_status)
        } else {
            None
        }
    });
    if let Some(h) = status_hwnd {
        if !h.is_null() {
            unsafe {
                set_text(h, msg);
                InvalidateRect(h, null(), 1);
            }
        }
    }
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

pub fn open_settings_dialog(main_hwnd: HWND, cfg: &WidgetConfig) {
    // If already open, bring to front without holding RefCell borrow during Win32 calls.
    let existing = SETTINGS_CTX.with(|cell| {
        let Ok(guard) = cell.try_borrow() else {
            return None;
        };
        guard.as_ref().map(|c| c.hwnd)
    });
    if let Some(h) = existing {
        if !h.is_null() {
            unsafe {
                ShowWindow(h, SW_SHOW);
                SetForegroundWindow(h);
            }
            return;
        }
    }

    unsafe {
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_BAR_CLASSES,
        };
        InitCommonControlsEx(&icc);

        let hinst = GetModuleHandleW(null());
        let cls_name = to_wide_z("QLVB_PureSettings_Class");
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

        let dpi = GetDpiForSystem().max(96) as f32;
        let scale = dpi / 96.0;
        let client_w = sx(CLIENT_LOGICAL_W, scale);
        let client_h = sx(CLIENT_LOGICAL_H, scale);

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: client_w,
            bottom: client_h,
        };
        AdjustWindowRectEx(&mut rc, style, 0, 0);
        let win_w = rc.right - rc.left;
        let win_h = rc.bottom - rc.top;

        let scr_w = GetSystemMetrics(SM_CXSCREEN);
        let scr_h = GetSystemMetrics(SM_CYSCREEN);
        let x = ((scr_w - win_w) / 2).max(16);
        let y = ((scr_h - win_h) / 2).max(16);

        let title = to_wide_z("Cài đặt QLVB Calendar");
        let hwnd = CreateWindowExW(
            0,
            cls_name.as_ptr(),
            title.as_ptr(),
            style | WS_VISIBLE,
            x,
            y,
            win_w,
            win_h,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        if hwnd.is_null() {
            return;
        }

        if !app_icon.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL, app_icon as LPARAM);
            SendMessageW(hwnd, WM_SETICON, ICON_BIG, app_icon as LPARAM);
        }

        let font = make_font(12.0, scale, 400);
        let font_bold = make_font(12.0, scale, 600);
        let font_title = make_font(15.0, scale, 700);
        let font_small = make_font(11.0, scale, 400);
        let bg_brush = CreateSolidBrush(COLOR_BG);
        let card_brush = CreateSolidBrush(COLOR_CARD);
        let header_brush = CreateSolidBrush(COLOR_HEADER);
        let accent_brush = CreateSolidBrush(COLOR_HEADER_ACCENT);
        let border_pen = CreatePen(PEN_SOLID, sx(1.0, scale).max(1), COLOR_CARD_BORDER);

        let pad_x = sx(28.0, scale);
        let full_w = sx(CLIENT_LOGICAL_W - 56.0, scale);

        // Header labels (drawn over dark navy banner y=0..56)
        create_ctrl(
            hinst,
            hwnd,
            "STATIC",
            "QLVB Calendar — Cài đặt",
            0,
            0,
            sx(18.0, scale),
            sx(10.0, scale),
            sx(CLIENT_LOGICAL_W - 36.0, scale),
            sx(22.0, scale),
            ID_LBL_HEADER_TITLE,
            font_title,
        );
        create_ctrl(
            hinst,
            hwnd,
            "STATIC",
            "Chạy thuần Rust · Không dùng WebView2 · Kéo thanh trượt xem trực tiếp",
            0,
            0,
            sx(18.0, scale),
            sx(33.0, scale),
            sx(CLIENT_LOGICAL_W - 36.0, scale),
            sx(16.0, scale),
            ID_LBL_HEADER_SUB,
            font_small,
        );

        // ===== CARD 1: Đồng bộ Google Sheets (card y=68..314) =====
        let mut cy = 78.0;
        create_ctrl(
            hinst,
            hwnd,
            "STATIC",
            "ĐỒNG BỘ GOOGLE SHEETS",
            0,
            0,
            pad_x,
            sx(cy, scale),
            full_w,
            sx(18.0, scale),
            ID_LBL_SEC_1,
            font_bold,
        );
        cy += 22.0;

        create_ctrl(
            hinst,
            hwnd,
            "STATIC",
            "Kết nối nhanh (dán mã QLVB_SYNC_V1:... từ QLVB PRO)",
            0,
            0,
            pad_x,
            sx(cy, scale),
            full_w,
            sx(17.0, scale),
            0,
            font_small,
        );
        cy += 19.0;

        let ctrl_bundle = create_ctrl(
            hinst,
            hwnd,
            "EDIT",
            "",
            WS_BORDER | WS_TABSTOP | ES_MULTILINE as u32 | ES_AUTOVSCROLL | WS_VSCROLL,
            0,
            pad_x,
            sx(cy, scale),
            full_w,
            sx(50.0, scale),
            ID_BUNDLE_EDIT,
            font,
        );
        SendMessageW(ctrl_bundle, EM_SETLIMITTEXT, 65535, 0);
        cy += 56.0;

        create_ctrl(
            hinst,
            hwnd,
            "BUTTON",
            "Giải mã && Đồng bộ nhanh",
            WS_TABSTOP,
            0,
            pad_x,
            sx(cy, scale),
            full_w,
            sx(28.0, scale),
            ID_BTN_APPLY_BUNDLE,
            font_bold,
        );
        cy += 36.0;

        create_ctrl(
            hinst,
            hwnd,
            "STATIC",
            "Hoặc nhập URL Apps Script && SYNC_SECRET thủ công",
            0,
            0,
            pad_x,
            sx(cy, scale),
            full_w,
            sx(17.0, scale),
            0,
            font_small,
        );
        cy += 19.0;

        let ctrl_url = create_ctrl(
            hinst,
            hwnd,
            "EDIT",
            &cfg.web_app_url,
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            0,
            pad_x,
            sx(cy, scale),
            full_w,
            sx(24.0, scale),
            ID_URL_EDIT,
            font,
        );
        SendMessageW(ctrl_url, EM_SETLIMITTEXT, 4096, 0);
        cy += 30.0;

        let toggle_w = sx(62.0, scale);
        let gap_x = sx(6.0, scale);
        let ctrl_secret = create_ctrl(
            hinst,
            hwnd,
            "EDIT",
            &cfg.secret,
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32 | ES_PASSWORD as u32,
            0,
            pad_x,
            sx(cy, scale),
            full_w - toggle_w - gap_x,
            sx(24.0, scale),
            ID_SECRET_EDIT,
            font,
        );
        SendMessageW(ctrl_secret, EM_SETLIMITTEXT, 512, 0);
        let ctrl_toggle_secret = create_ctrl(
            hinst,
            hwnd,
            "BUTTON",
            "Hiện",
            WS_TABSTOP,
            0,
            pad_x + full_w - toggle_w,
            sx(cy, scale),
            toggle_w,
            sx(24.0, scale),
            ID_BTN_TOGGLE_SECRET,
            font,
        );
        cy += 30.0;

        create_ctrl(
            hinst,
            hwnd,
            "BUTTON",
            "Lưu && Kéo dữ liệu",
            WS_TABSTOP,
            0,
            pad_x,
            sx(cy, scale),
            full_w,
            sx(27.0, scale),
            ID_BTN_SAVE_SYNC,
            font,
        );
        cy += 33.0;

        let ctrl_status = create_ctrl(
            hinst,
            hwnd,
            "STATIC",
            "Sẵn sàng kết nối. Kéo thanh trượt bên dưới để chỉnh độ mờ trực tiếp.",
            0,
            0,
            pad_x,
            sx(cy, scale),
            full_w,
            sx(32.0, scale),
            ID_LBL_STATUS,
            font_small,
        );

        // ===== CARD 2: Kính mờ & Giao diện (card y=326..506) =====
        cy = 336.0;
        create_ctrl(
            hinst,
            hwnd,
            "STATIC",
            "KÍNH MỜ && GIAO DIỆN",
            0,
            0,
            pad_x,
            sx(cy, scale),
            full_w,
            sx(18.0, scale),
            ID_LBL_SEC_2,
            font_bold,
        );
        cy += 24.0;

        let lbl_col_w = sx(94.0, scale);
        let ctrl_col_x = pad_x + lbl_col_w + sx(6.0, scale);
        let ctrl_col_w = full_w - lbl_col_w - sx(6.0, scale);

        create_ctrl(
            hinst,
            hwnd,
            "STATIC",
            "Chế độ mờ:",
            0,
            0,
            pad_x,
            sx(cy + 4.0, scale),
            lbl_col_w,
            sx(18.0, scale),
            0,
            font,
        );
        let ctrl_blur_mode = create_ctrl(
            hinst,
            hwnd,
            "COMBOBOX",
            "",
            CBS_DROPDOWNLIST | WS_TABSTOP,
            0,
            ctrl_col_x,
            sx(cy, scale),
            ctrl_col_w,
            sx(140.0, scale),
            ID_COMBO_BLUR_MODE,
            font,
        );
        for item in [
            "Mờ nền sâu (Gaussian tùy chỉnh)",
            "Blur Windows (xuyên cửa sổ DWM)",
            "Acrylic Win11 (hiệu ứng gốc)",
        ] {
            let w = to_wide_z(item);
            SendMessageW(ctrl_blur_mode, CB_ADDSTRING, 0, w.as_ptr() as LPARAM);
        }
        let blur_idx: isize = match cfg.blur_mode.as_str() {
            "dwm_blur" => 1,
            "acrylic" => 2,
            _ => 0,
        };
        SendMessageW(ctrl_blur_mode, CB_SETCURSEL, blur_idx as WPARAM, 0);
        cy += 32.0;

        create_ctrl(
            hinst,
            hwnd,
            "STATIC",
            "Tông kính:",
            0,
            0,
            pad_x,
            sx(cy + 4.0, scale),
            lbl_col_w,
            sx(18.0, scale),
            0,
            font,
        );
        let ctrl_theme = create_ctrl(
            hinst,
            hwnd,
            "COMBOBOX",
            "",
            CBS_DROPDOWNLIST | WS_TABSTOP,
            0,
            ctrl_col_x,
            sx(cy, scale),
            ctrl_col_w,
            sx(120.0, scale),
            ID_COMBO_THEME,
            font,
        );
        for item in ["Tối (chữ trắng rõ)", "Sáng (chữ tối rõ)", "Trong suốt"] {
            let w = to_wide_z(item);
            SendMessageW(ctrl_theme, CB_ADDSTRING, 0, w.as_ptr() as LPARAM);
        }
        let theme_idx: isize = match cfg.theme.as_str() {
            "light" => 1,
            "clear" => 2,
            _ => 0,
        };
        SendMessageW(ctrl_theme, CB_SETCURSEL, theme_idx as WPARAM, 0);
        cy += 34.0;

        let val_w = sx(58.0, scale);
        create_ctrl(
            hinst,
            hwnd,
            "STATIC",
            "Độ mờ nền (chế độ Mờ nền sâu):",
            0,
            0,
            pad_x,
            sx(cy, scale),
            full_w - val_w,
            sx(17.0, scale),
            0,
            font,
        );
        let ctrl_lbl_blur_val = create_ctrl(
            hinst,
            hwnd,
            "STATIC",
            &format!("{} px", cfg.blur_radius),
            0x0002, // SS_RIGHT
            0,
            pad_x + full_w - val_w,
            sx(cy, scale),
            val_w,
            sx(17.0, scale),
            ID_LBL_BLUR_VAL,
            font_bold,
        );
        cy += 19.0;

        let ctrl_slider_blur = CreateWindowExW(
            0,
            TRACKBAR_CLASSW,
            null(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            pad_x,
            sx(cy, scale),
            full_w,
            sx(26.0, scale),
            hwnd,
            ID_SLIDER_BLUR as HWND,
            hinst,
            null(),
        );
        SendMessageW(ctrl_slider_blur, TBM_SETRANGE, 1, ((36i32 << 16) | 0i32) as LPARAM);
        SendMessageW(ctrl_slider_blur, TBM_SETPOS, 1, cfg.blur_radius.min(36) as LPARAM);
        cy += 30.0;

        create_ctrl(
            hinst,
            hwnd,
            "STATIC",
            "Độ phủ màu kính (giữ thấp để thấy blur rõ):",
            0,
            0,
            pad_x,
            sx(cy, scale),
            full_w - val_w,
            sx(17.0, scale),
            0,
            font,
        );
        let ctrl_lbl_tint_val = create_ctrl(
            hinst,
            hwnd,
            "STATIC",
            &format!("{}%", cfg.tint_pct),
            0x0002, // SS_RIGHT
            0,
            pad_x + full_w - val_w,
            sx(cy, scale),
            val_w,
            sx(17.0, scale),
            ID_LBL_TINT_VAL,
            font_bold,
        );
        cy += 19.0;

        let ctrl_slider_tint = CreateWindowExW(
            0,
            TRACKBAR_CLASSW,
            null(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            pad_x,
            sx(cy, scale),
            full_w,
            sx(26.0, scale),
            hwnd,
            ID_SLIDER_TINT as HWND,
            hinst,
            null(),
        );
        SendMessageW(ctrl_slider_tint, TBM_SETRANGE, 1, ((85i32 << 16) | 0i32) as LPARAM);
        SendMessageW(ctrl_slider_tint, TBM_SETPOS, 1, cfg.tint_pct.min(85) as LPARAM);

        // ===== CARD 3: Hệ thống & Vị trí (card y=518..618) =====
        cy = 528.0;
        create_ctrl(
            hinst,
            hwnd,
            "STATIC",
            "TÙY CHỌN HỆ THỐNG",
            0,
            0,
            pad_x,
            sx(cy, scale),
            full_w,
            sx(18.0, scale),
            ID_LBL_SEC_3,
            font_bold,
        );
        cy += 22.0;

        create_ctrl(
            hinst,
            hwnd,
            "STATIC",
            "Tự đồng bộ mỗi:",
            0,
            0,
            pad_x,
            sx(cy + 4.0, scale),
            sx(108.0, scale),
            sx(18.0, scale),
            0,
            font,
        );
        let ctrl_interval = create_ctrl(
            hinst,
            hwnd,
            "COMBOBOX",
            "",
            CBS_DROPDOWNLIST | WS_TABSTOP,
            0,
            pad_x + sx(112.0, scale),
            sx(cy, scale),
            sx(104.0, scale),
            sx(120.0, scale),
            ID_COMBO_INTERVAL,
            font,
        );
        for item in ["5 phút", "10 phút", "15 phút", "30 phút"] {
            let w = to_wide_z(item);
            SendMessageW(ctrl_interval, CB_ADDSTRING, 0, w.as_ptr() as LPARAM);
        }
        let int_idx: isize = match cfg.sync_interval_min {
            5 => 0,
            15 => 2,
            30 => 3,
            _ => 1,
        };
        SendMessageW(ctrl_interval, CB_SETCURSEL, int_idx as WPARAM, 0);

        let reset_w = sx(104.0, scale);
        create_ctrl(
            hinst,
            hwnd,
            "BUTTON",
            "Về góc phải",
            WS_TABSTOP,
            0,
            pad_x + full_w - reset_w,
            sx(cy, scale),
            reset_w,
            sx(24.0, scale),
            ID_BTN_RESET_POS,
            font,
        );
        cy += 30.0;

        let ctrl_chk_notify = create_ctrl(
            hinst,
            hwnd,
            "BUTTON",
            "Thông báo cảnh báo Windows (khay hệ thống)",
            BS_AUTOCHECKBOX | WS_TABSTOP,
            0,
            pad_x,
            sx(cy, scale),
            full_w,
            sx(20.0, scale),
            ID_CHK_NOTIFY,
            font,
        );
        SendMessageW(
            ctrl_chk_notify,
            BM_SETCHECK,
            if cfg.notify_enabled {
                BST_CHECKED
            } else {
                BST_UNCHECKED
            },
            0,
        );
        cy += 22.0;

        let half_w = (full_w - sx(10.0, scale)) / 2;
        let ctrl_chk_autostart = create_ctrl(
            hinst,
            hwnd,
            "BUTTON",
            "Khởi động cùng Windows",
            BS_AUTOCHECKBOX | WS_TABSTOP,
            0,
            pad_x,
            sx(cy, scale),
            half_w,
            sx(20.0, scale),
            ID_CHK_AUTOSTART,
            font,
        );
        SendMessageW(
            ctrl_chk_autostart,
            BM_SETCHECK,
            if is_autostart_enabled() {
                BST_CHECKED
            } else {
                BST_UNCHECKED
            },
            0,
        );

        let ctrl_chk_locked = create_ctrl(
            hinst,
            hwnd,
            "BUTTON",
            "Khóa vị trí Desktop",
            BS_AUTOCHECKBOX | WS_TABSTOP,
            0,
            pad_x + half_w + sx(10.0, scale),
            sx(cy, scale),
            half_w,
            sx(20.0, scale),
            ID_CHK_LOCKED,
            font,
        );
        SendMessageW(
            ctrl_chk_locked,
            BM_SETCHECK,
            if cfg.locked {
                BST_CHECKED
            } else {
                BST_UNCHECKED
            },
            0,
        );

        // ===== FOOTER (y=628..658) =====
        let data_folder = resolve_data_dir()
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("QLVB_PureWidget_Data")
            .to_string();
        let meta = format!(
            "Bảng tính: {}\nLưu tại: {}",
            cfg.spreadsheet_name.as_deref().unwrap_or("Chưa kết nối"),
            data_folder
        );
        let close_w = sx(80.0, scale);
        let ctrl_meta = create_ctrl(
            hinst,
            hwnd,
            "STATIC",
            &meta,
            0,
            0,
            sx(16.0, scale),
            sx(626.0, scale),
            sx(CLIENT_LOGICAL_W - 32.0, scale) - close_w - sx(10.0, scale),
            sx(32.0, scale),
            ID_LBL_META,
            font_small,
        );
        create_ctrl(
            hinst,
            hwnd,
            "BUTTON",
            "Đóng",
            WS_TABSTOP,
            0,
            sx(CLIENT_LOGICAL_W - 16.0, scale) - close_w,
            sx(628.0, scale),
            close_w,
            sx(28.0, scale),
            ID_BTN_CLOSE,
            font_bold,
        );

        SETTINGS_CTX.with(|cell| {
            *cell.borrow_mut() = Some(SettingsCtx {
                hwnd,
                main_hwnd,
                scale,
                font,
                font_bold,
                font_title,
                font_small,
                bg_brush,
                card_brush,
                header_brush,
                accent_brush,
                border_pen,
                secret_hidden: true,
                status_tone: STATUS_INFO,
                blur_mode: cfg.blur_mode.clone(),
                theme: cfg.theme.clone(),
                blur_radius: cfg.blur_radius,
                tint_pct: cfg.tint_pct,
                sync_interval_min: cfg.sync_interval_min,
                notify_enabled: cfg.notify_enabled,
                locked: cfg.locked,
                web_app_url: cfg.web_app_url.clone(),
                secret: cfg.secret.clone(),
                ctrl_bundle,
                ctrl_url,
                ctrl_secret,
                ctrl_toggle_secret,
                ctrl_blur_mode,
                ctrl_theme,
                ctrl_slider_blur,
                ctrl_lbl_blur_val,
                ctrl_slider_tint,
                ctrl_lbl_tint_val,
                ctrl_interval,
                ctrl_chk_notify,
                ctrl_chk_autostart,
                ctrl_chk_locked,
                ctrl_status,
                ctrl_meta,
            });
        });

        InvalidateRect(hwnd, null(), 1);
        SetForegroundWindow(hwnd);
    }
}

unsafe fn draw_card(hdc: HDC, left: i32, top: i32, right: i32, bottom: i32, radius: i32, brush: HBRUSH, pen: HPEN) {
    let old_brush = SelectObject(hdc, brush as _);
    let old_pen = SelectObject(hdc, pen as _);
    RoundRect(hdc, left, top, right, bottom, radius, radius);
    SelectObject(hdc, old_brush);
    SelectObject(hdc, old_pen);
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
            let paint_info = SETTINGS_CTX.with(|cell| {
                let Ok(guard) = cell.try_borrow() else {
                    return None;
                };
                guard
                    .as_ref()
                    .map(|c| (c.scale, c.bg_brush, c.card_brush, c.header_brush, c.accent_brush, c.border_pen))
            });
            if let Some((scale, bg_brush, card_brush, header_brush, accent_brush, border_pen)) =
                paint_info
            {
                let mut rc = RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                GetClientRect(hwnd, &mut rc);
                FillRect(hdc, &rc, bg_brush);

                // Dark navy header strip
                let hdr_rc = RECT {
                    left: 0,
                    top: 0,
                    right: rc.right,
                    bottom: sx(56.0, scale),
                };
                FillRect(hdc, &hdr_rc, header_brush);
                let accent_rc = RECT {
                    left: 0,
                    top: sx(54.0, scale),
                    right: rc.right,
                    bottom: sx(56.0, scale),
                };
                FillRect(hdc, &accent_rc, accent_brush);

                let card_l = sx(14.0, scale);
                let card_r = sx(CLIENT_LOGICAL_W - 14.0, scale);
                let radius = sx(14.0, scale);
                // Card 1: Sync
                draw_card(hdc, card_l, sx(68.0, scale), card_r, sx(316.0, scale), radius, card_brush, border_pen);
                // Card 2: Glass & Blur
                draw_card(hdc, card_l, sx(326.0, scale), card_r, sx(508.0, scale), radius, card_brush, border_pen);
                // Card 3: System & Position
                draw_card(hdc, card_l, sx(518.0, scale), card_r, sx(616.0, scale), radius, card_brush, border_pen);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let hdc = wparam as HDC;
            let ctrl = lparam as HWND;
            let res = SETTINGS_CTX.with(|cell| {
                let Ok(guard) = cell.try_borrow() else {
                    return None;
                };
                let c = guard.as_ref()?;
                let id = if ctrl == c.ctrl_status {
                    ID_LBL_STATUS
                } else if ctrl == c.ctrl_meta {
                    ID_LBL_META
                } else if ctrl == c.ctrl_lbl_blur_val {
                    ID_LBL_BLUR_VAL
                } else if ctrl == c.ctrl_lbl_tint_val {
                    ID_LBL_TINT_VAL
                } else {
                    0
                };
                Some((
                    id,
                    c.status_tone,
                    c.card_brush,
                    c.bg_brush,
                    c.header_brush,
                    c.hwnd,
                ))
            });
            if let Some((id, status_tone, card_brush, bg_brush, header_brush, dlg_hwnd)) = res {
                let ctrl_id = windows_sys::Win32::UI::WindowsAndMessaging::GetDlgCtrlID(ctrl) as isize;
                let effective_id = if id != 0 { id } else { ctrl_id };
                let _ = dlg_hwnd;
                match effective_id {
                    ID_LBL_HEADER_TITLE => {
                        SetBkMode(hdc, BK_TRANSPARENT);
                        SetBkColor(hdc, COLOR_HEADER);
                        SetTextColor(hdc, COLOR_HEADER_TEXT);
                        return header_brush as LRESULT;
                    }
                    ID_LBL_HEADER_SUB => {
                        SetBkMode(hdc, BK_TRANSPARENT);
                        SetBkColor(hdc, COLOR_HEADER);
                        SetTextColor(hdc, COLOR_HEADER_SUB);
                        return header_brush as LRESULT;
                    }
                    ID_LBL_META => {
                        SetBkMode(hdc, BK_TRANSPARENT);
                        SetBkColor(hdc, COLOR_BG);
                        SetTextColor(hdc, COLOR_TEXT_MUTED);
                        return bg_brush as LRESULT;
                    }
                    ID_LBL_SEC_1 | ID_LBL_SEC_2 | ID_LBL_SEC_3 => {
                        SetBkMode(hdc, BK_TRANSPARENT);
                        SetBkColor(hdc, COLOR_CARD);
                        SetTextColor(hdc, COLOR_TEXT_PRIMARY);
                        return card_brush as LRESULT;
                    }
                    ID_LBL_BLUR_VAL | ID_LBL_TINT_VAL => {
                        SetBkMode(hdc, BK_TRANSPARENT);
                        SetBkColor(hdc, COLOR_CARD);
                        SetTextColor(hdc, COLOR_ACCENT);
                        return card_brush as LRESULT;
                    }
                    ID_LBL_STATUS => {
                        SetBkMode(hdc, BK_TRANSPARENT);
                        SetBkColor(hdc, COLOR_CARD);
                        let color = match status_tone {
                            STATUS_SUCCESS => COLOR_SUCCESS,
                            STATUS_ERROR => COLOR_ERROR,
                            _ => COLOR_TEXT_MUTED,
                        };
                        SetTextColor(hdc, color);
                        return card_brush as LRESULT;
                    }
                    _ => {
                        SetBkMode(hdc, BK_TRANSPARENT);
                        SetBkColor(hdc, COLOR_CARD);
                        SetTextColor(hdc, COLOR_TEXT_BODY);
                        return card_brush as LRESULT;
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as isize;
            let code = ((wparam >> 16) & 0xFFFF) as u32;

            // IMPORTANT: Always read handles/state, drop RefCell borrow BEFORE calling
            // SetWindowTextW / SendMessageW / PostMessageW / DestroyWindow!
            // SetWindowTextW on an EDIT fires synchronous EN_CHANGE notifications back into
            // settings_wndproc, which would otherwise trigger a RefCell BorrowMutError and abort.
            match id {
                ID_BTN_APPLY_BUNDLE => {
                    let ctrl_bundle = SETTINGS_CTX.with(|cell| {
                        cell.try_borrow().ok().and_then(|g| g.as_ref().map(|c| c.ctrl_bundle))
                    });
                    let Some(ctrl_bundle) = ctrl_bundle else {
                        return 0;
                    };
                    let raw = get_window_text(ctrl_bundle);
                    match decode_quick_bundle(&raw) {
                        Ok(decoded) => {
                            let handles = SETTINGS_CTX.with(|cell| {
                                let Ok(mut guard) = cell.try_borrow_mut() else {
                                    return None;
                                };
                                let c = guard.as_mut()?;
                                c.web_app_url = decoded.web_app_url.clone();
                                c.secret = decoded.secret.clone();
                                c.status_tone = STATUS_SUCCESS;
                                Some((c.main_hwnd, c.ctrl_url, c.ctrl_secret, c.ctrl_bundle, c.ctrl_status))
                            });
                            if let Some((main_hwnd, ctrl_url, ctrl_secret, ctrl_bundle, ctrl_status)) = handles {
                                set_text(ctrl_url, &decoded.web_app_url);
                                set_text(ctrl_secret, &decoded.secret);
                                set_text(ctrl_bundle, "");
                                set_text(ctrl_status, "Đã giải mã! Đang tải dữ liệu từ Google Sheets...");
                                InvalidateRect(ctrl_status, null(), 1);
                                PostMessageW(main_hwnd, WM_APP_SETTINGS_SYNC, 0, 0);
                            }
                        }
                        Err(e) => {
                            update_status_inline(&e, STATUS_ERROR);
                        }
                    }
                }
                ID_BTN_TOGGLE_SECRET => {
                    let next = SETTINGS_CTX.with(|cell| {
                        let Ok(mut guard) = cell.try_borrow_mut() else {
                            return None;
                        };
                        let c = guard.as_mut()?;
                        c.secret_hidden = !c.secret_hidden;
                        Some((c.secret_hidden, c.ctrl_secret, c.ctrl_toggle_secret))
                    });
                    if let Some((hidden, ctrl_secret, ctrl_toggle)) = next {
                        if hidden {
                            SendMessageW(ctrl_secret, EM_SETPASSWORDCHAR, '*' as WPARAM, 0);
                            set_text(ctrl_toggle, "Hiện");
                        } else {
                            SendMessageW(ctrl_secret, EM_SETPASSWORDCHAR, 0, 0);
                            set_text(ctrl_toggle, "Ẩn");
                        }
                        InvalidateRect(ctrl_secret, null(), 1);
                    }
                }
                ID_BTN_SAVE_SYNC => {
                    let ctrls = SETTINGS_CTX.with(|cell| {
                        cell.try_borrow()
                            .ok()
                            .and_then(|g| g.as_ref().map(|c| (c.ctrl_url, c.ctrl_secret, c.main_hwnd)))
                    });
                    let Some((ctrl_url, ctrl_secret, main_hwnd)) = ctrls else {
                        return 0;
                    };
                    let url = get_window_text(ctrl_url).trim().to_string();
                    let sec = get_window_text(ctrl_secret).trim().to_string();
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
                    let updated = SETTINGS_CTX.with(|cell| {
                        let Ok(mut guard) = cell.try_borrow_mut() else {
                            return false;
                        };
                        if let Some(ref mut c) = *guard {
                            c.web_app_url = url;
                            c.secret = sec;
                            true
                        } else {
                            false
                        }
                    });
                    if updated {
                        update_status_inline("Đang đồng bộ từ Google Sheets...", STATUS_INFO);
                        PostMessageW(main_hwnd, WM_APP_SETTINGS_SYNC, 0, 0);
                    }
                }
                ID_COMBO_BLUR_MODE if code == CBN_SELCHANGE => {
                    let ctrl = SETTINGS_CTX.with(|cell| {
                        cell.try_borrow().ok().and_then(|g| g.as_ref().map(|c| (c.ctrl_blur_mode, c.main_hwnd)))
                    });
                    if let Some((combo, main_hwnd)) = ctrl {
                        let idx = SendMessageW(combo, CB_GETCURSEL, 0, 0);
                        let mode = match idx {
                            1 => "dwm_blur".to_string(),
                            2 => "acrylic".to_string(),
                            _ => "wallpaper".to_string(),
                        };
                        let ok = SETTINGS_CTX.with(|cell| {
                            if let Ok(mut guard) = cell.try_borrow_mut() {
                                if let Some(ref mut c) = *guard {
                                    c.blur_mode = mode;
                                    return true;
                                }
                            }
                            false
                        });
                        if ok {
                            PostMessageW(main_hwnd, WM_APP_SETTINGS_VISUAL, 0, 0);
                        }
                    }
                }
                ID_COMBO_THEME if code == CBN_SELCHANGE => {
                    let ctrl = SETTINGS_CTX.with(|cell| {
                        cell.try_borrow().ok().and_then(|g| g.as_ref().map(|c| (c.ctrl_theme, c.main_hwnd)))
                    });
                    if let Some((combo, main_hwnd)) = ctrl {
                        let idx = SendMessageW(combo, CB_GETCURSEL, 0, 0);
                        let theme = match idx {
                            1 => "light".to_string(),
                            2 => "clear".to_string(),
                            _ => "dark".to_string(),
                        };
                        let ok = SETTINGS_CTX.with(|cell| {
                            if let Ok(mut guard) = cell.try_borrow_mut() {
                                if let Some(ref mut c) = *guard {
                                    c.theme = theme;
                                    return true;
                                }
                            }
                            false
                        });
                        if ok {
                            PostMessageW(main_hwnd, WM_APP_SETTINGS_VISUAL, 0, 0);
                        }
                    }
                }
                ID_COMBO_INTERVAL if code == CBN_SELCHANGE => {
                    let ctrl = SETTINGS_CTX.with(|cell| {
                        cell.try_borrow().ok().and_then(|g| g.as_ref().map(|c| (c.ctrl_interval, c.main_hwnd)))
                    });
                    if let Some((combo, main_hwnd)) = ctrl {
                        let idx = SendMessageW(combo, CB_GETCURSEL, 0, 0);
                        let mins = match idx {
                            0 => 5,
                            2 => 15,
                            3 => 30,
                            _ => 10,
                        };
                        let ok = SETTINGS_CTX.with(|cell| {
                            if let Ok(mut guard) = cell.try_borrow_mut() {
                                if let Some(ref mut c) = *guard {
                                    c.sync_interval_min = mins;
                                    return true;
                                }
                            }
                            false
                        });
                        if ok {
                            PostMessageW(main_hwnd, WM_APP_SETTINGS_INTERVAL, 0, 0);
                        }
                    }
                }
                ID_CHK_NOTIFY => {
                    let ctrl = SETTINGS_CTX.with(|cell| {
                        cell.try_borrow().ok().and_then(|g| g.as_ref().map(|c| (c.ctrl_chk_notify, c.main_hwnd)))
                    });
                    if let Some((chk, main_hwnd)) = ctrl {
                        let checked = SendMessageW(chk, BM_GETCHECK, 0, 0) as usize == BST_CHECKED;
                        let ok = SETTINGS_CTX.with(|cell| {
                            if let Ok(mut guard) = cell.try_borrow_mut() {
                                if let Some(ref mut c) = *guard {
                                    c.notify_enabled = checked;
                                    return true;
                                }
                            }
                            false
                        });
                        if ok {
                            PostMessageW(main_hwnd, WM_APP_SETTINGS_VISUAL, 0, 0);
                        }
                    }
                }
                ID_CHK_LOCKED => {
                    let ctrl = SETTINGS_CTX.with(|cell| {
                        cell.try_borrow().ok().and_then(|g| g.as_ref().map(|c| (c.ctrl_chk_locked, c.main_hwnd)))
                    });
                    if let Some((chk, main_hwnd)) = ctrl {
                        let checked = SendMessageW(chk, BM_GETCHECK, 0, 0) as usize == BST_CHECKED;
                        let ok = SETTINGS_CTX.with(|cell| {
                            if let Ok(mut guard) = cell.try_borrow_mut() {
                                if let Some(ref mut c) = *guard {
                                    c.locked = checked;
                                    return true;
                                }
                            }
                            false
                        });
                        if ok {
                            PostMessageW(main_hwnd, WM_APP_SETTINGS_VISUAL, 0, 0);
                        }
                    }
                }
                ID_CHK_AUTOSTART => {
                    let chk = SETTINGS_CTX.with(|cell| {
                        cell.try_borrow().ok().and_then(|g| g.as_ref().map(|c| c.ctrl_chk_autostart))
                    });
                    if let Some(chk) = chk {
                        let want = SendMessageW(chk, BM_GETCHECK, 0, 0) as usize == BST_CHECKED;
                        if let Err(e) = set_autostart_enabled(want) {
                            update_status_inline(&format!("Lỗi khởi động cùng Windows: {}", e), STATUS_ERROR);
                            SendMessageW(
                                chk,
                                BM_SETCHECK,
                                if is_autostart_enabled() {
                                    BST_CHECKED
                                } else {
                                    BST_UNCHECKED
                                },
                                0,
                            );
                        } else {
                            let msg = if want {
                                "Đã bật tự khởi động cùng Windows."
                            } else {
                                "Đã tắt tự khởi động cùng Windows."
                            };
                            update_status_inline(msg, STATUS_SUCCESS);
                        }
                    }
                }
                ID_BTN_RESET_POS => {
                    let main_hwnd = SETTINGS_CTX.with(|cell| {
                        cell.try_borrow().ok().and_then(|g| g.as_ref().map(|c| c.main_hwnd))
                    });
                    if let Some(mh) = main_hwnd {
                        PostMessageW(mh, WM_APP_SETTINGS_RESET_POS, 0, 0);
                        update_status_inline("Đã đưa lịch về góc phải phía trên màn hình.", STATUS_SUCCESS);
                    }
                }
                ID_BTN_CLOSE => {
                    DestroyWindow(hwnd);
                }
                _ => {}
            }
            0
        }
        WM_HSCROLL => {
            let src = lparam as HWND;
            let info = SETTINGS_CTX.with(|cell| {
                cell.try_borrow().ok().and_then(|g| {
                    g.as_ref().map(|c| {
                        (
                            c.ctrl_slider_blur,
                            c.ctrl_lbl_blur_val,
                            c.ctrl_slider_tint,
                            c.ctrl_lbl_tint_val,
                            c.main_hwnd,
                        )
                    })
                })
            });
            if let Some((s_blur, lbl_blur, s_tint, lbl_tint, main_hwnd)) = info {
                if src == s_blur {
                    let pos = SendMessageW(s_blur, TBM_GETPOS, 0, 0).clamp(0, 36) as u32;
                    let ok = SETTINGS_CTX.with(|cell| {
                        if let Ok(mut guard) = cell.try_borrow_mut() {
                            if let Some(ref mut c) = *guard {
                                c.blur_radius = pos;
                                return true;
                            }
                        }
                        false
                    });
                    if ok {
                        set_text(lbl_blur, &format!("{} px", pos));
                        InvalidateRect(lbl_blur, null(), 1);
                        PostMessageW(main_hwnd, WM_APP_SETTINGS_VISUAL, 0, 0);
                    }
                } else if src == s_tint {
                    let pos = SendMessageW(s_tint, TBM_GETPOS, 0, 0).clamp(0, 85) as u8;
                    let ok = SETTINGS_CTX.with(|cell| {
                        if let Ok(mut guard) = cell.try_borrow_mut() {
                            if let Some(ref mut c) = *guard {
                                c.tint_pct = pos;
                                return true;
                            }
                        }
                        false
                    });
                    if ok {
                        set_text(lbl_tint, &format!("{}%", pos));
                        InvalidateRect(lbl_tint, null(), 1);
                        PostMessageW(main_hwnd, WM_APP_SETTINGS_VISUAL, 0, 0);
                    }
                }
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            let taken = SETTINGS_CTX.with(|cell| cell.try_borrow_mut().ok().and_then(|mut g| g.take()));
            if let Some(ctx) = taken {
                for f in [ctx.font, ctx.font_bold, ctx.font_title, ctx.font_small] {
                    if !f.is_null() {
                        DeleteObject(f as _);
                    }
                }
                for b in [ctx.bg_brush, ctx.card_brush, ctx.header_brush, ctx.accent_brush] {
                    if !b.is_null() {
                        DeleteObject(b as _);
                    }
                }
                if !ctx.border_pen.is_null() {
                    DeleteObject(ctx.border_pen as _);
                }
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
