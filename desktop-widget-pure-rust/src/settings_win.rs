use crate::desktop_pin::{is_autostart_enabled, set_autostart_enabled};
use crate::sync::{decode_quick_bundle, is_valid_apps_script_url, resolve_data_dir, WidgetConfig};
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontW, DeleteObject, GetStockObject, HBRUSH, HFONT, WHITE_BRUSH,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    InitCommonControlsEx, ICC_BAR_CLASSES, INITCOMMONCONTROLSEX, TBM_SETPOS, TBM_SETRANGE,
    TRACKBAR_CLASSW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, GetWindowLongPtrW,
    GetWindowTextLengthW, GetWindowTextW, LoadCursorW, MessageBoxW, PostMessageW, RegisterClassW,
    SendMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowTextW, ShowWindow, BM_GETCHECK,
    BM_SETCHECK, CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, ES_AUTOHSCROLL, ES_MULTILINE,
    ES_PASSWORD, GWL_STYLE, IDC_ARROW, MB_ICONERROR, MB_ICONINFORMATION, MB_OK, SM_CXSCREEN,
    SM_CYSCREEN, SW_SHOW, WM_APP, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_HSCROLL, WM_SETFONT,
    WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
    WS_VSCROLL,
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

const BS_AUTOCHECKBOX: u32 = 0x0003;
const CBS_DROPDOWNLIST: u32 = 0x0003;
const CBN_SELCHANGE: u32 = 1;
const EM_SETPASSWORDCHAR: u32 = 0x00CC;
const TBM_GETPOS: u32 = 0x0400; // WM_USER
const BST_CHECKED: usize = 1;
const BST_UNCHECKED: usize = 0;

struct SettingsCtx {
    hwnd: HWND,
    main_hwnd: HWND,
    font: HFONT,
    font_bold: HFONT,
    secret_hidden: bool,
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
}

thread_local! {
    static SETTINGS_CTX: RefCell<Option<SettingsCtx>> = const { RefCell::new(None) };
    static CLASS_REGISTERED: RefCell<bool> = const { RefCell::new(false) };
}

fn to_wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn make_font(size_px: i32, bold: bool) -> HFONT {
    let face = to_wide_z("Segoe UI");
    CreateFontW(
        size_px,
        0,
        0,
        0,
        if bold { 700 } else { 400 },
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
        cell.borrow().as_ref().map(|c| {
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
        cell.borrow()
            .as_ref()
            .map(|c| (c.web_app_url.clone(), c.secret.clone()))
    })
}

pub fn take_pending_interval() -> Option<u32> {
    SETTINGS_CTX.with(|cell| cell.borrow().as_ref().map(|c| c.sync_interval_min))
}

pub fn set_settings_status(msg: &str) {
    SETTINGS_CTX.with(|cell| {
        if let Some(ref c) = *cell.borrow() {
            unsafe {
                set_text(c.ctrl_status, msg);
            }
        }
    });
}

pub fn open_settings_dialog(main_hwnd: HWND, cfg: &WidgetConfig) {
    // If already open, bring to front
    let existing = SETTINGS_CTX.with(|cell| cell.borrow().as_ref().map(|c| c.hwnd));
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

        let need_reg = CLASS_REGISTERED.with(|r| !*r.borrow());
        if need_reg {
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(settings_wndproc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: null_mut(),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: GetStockObject(WHITE_BRUSH as i32) as HBRUSH,
                lpszMenuName: null(),
                lpszClassName: cls_name.as_ptr(),
            };
            RegisterClassW(&wc);
            CLASS_REGISTERED.with(|r| *r.borrow_mut() = true);
        }

        let dlg_w = 392;
        let dlg_h = 548;
        let scr_w = GetSystemMetrics(SM_CXSCREEN);
        let scr_h = GetSystemMetrics(SM_CYSCREEN);
        let x = ((scr_w - dlg_w) / 2).max(20);
        let y = ((scr_h - dlg_h) / 2).max(20);

        let title = to_wide_z("Cài đặt QLVB Widget (Thuần Rust)");
        let hwnd = CreateWindowExW(
            0,
            cls_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            x,
            y,
            dlg_w,
            dlg_h,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        if hwnd.is_null() {
            return;
        }

        let font = make_font(-12, false);
        let font_bold = make_font(-12, true);
        let pad = 16;
        let full_w = 344;
        let mut cy = 14;

        // 1. Quick Sync Bundle
        create_ctrl(hinst, hwnd, "STATIC", "Kết nối nhanh (1 chạm — dán QLVB_SYNC_V1:...)", 0, 0, pad, cy, full_w, 18, 0, font_bold);
        cy += 20;
        let ctrl_bundle = create_ctrl(hinst, hwnd, "EDIT", "", WS_BORDER | WS_TABSTOP | ES_MULTILINE as u32 | WS_VSCROLL, 0, pad, cy, full_w, 46, ID_BUNDLE_EDIT, font);
        cy += 52;
        create_ctrl(hinst, hwnd, "BUTTON", "Giải mã && Đồng bộ", WS_TABSTOP, 0, pad, cy, full_w, 28, ID_BTN_APPLY_BUNDLE, font_bold);
        cy += 38;

        // 2. Manual URL + Secret
        create_ctrl(hinst, hwnd, "STATIC", "Hoặc Apps Script Web App thủ công", 0, 0, pad, cy, full_w, 18, 0, font_bold);
        cy += 20;
        let ctrl_url = create_ctrl(hinst, hwnd, "EDIT", &cfg.web_app_url, WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32, 0, pad, cy, full_w, 24, ID_URL_EDIT, font);
        cy += 30;
        let ctrl_secret = create_ctrl(hinst, hwnd, "EDIT", &cfg.secret, WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32 | ES_PASSWORD as u32, 0, pad, cy, full_w - 64, 24, ID_SECRET_EDIT, font);
        let ctrl_toggle_secret = create_ctrl(hinst, hwnd, "BUTTON", "Hiện", WS_TABSTOP, 0, pad + full_w - 58, cy, 58, 24, ID_BTN_TOGGLE_SECRET, font);
        cy += 30;
        create_ctrl(hinst, hwnd, "BUTTON", "Lưu && Kéo dữ liệu", WS_TABSTOP, 0, pad, cy, full_w, 26, ID_BTN_SAVE_SYNC, font);
        cy += 34;

        let ctrl_status = create_ctrl(hinst, hwnd, "STATIC", "Kéo thanh trượt bên dưới để xem trực tiếp độ mờ trên lịch.", 0, 0, pad, cy, full_w, 20, ID_LBL_STATUS, font);
        cy += 26;

        // 3. Glass & Blur Controls
        create_ctrl(hinst, hwnd, "STATIC", "Kính mờ (Blur) — không dùng WebView2", 0, 0, pad, cy, full_w, 18, 0, font_bold);
        cy += 22;

        create_ctrl(hinst, hwnd, "STATIC", "Chế độ mờ:", 0, 0, pad, cy + 4, 92, 18, 0, font);
        let ctrl_blur_mode = create_ctrl(hinst, hwnd, "COMBOBOX", "", CBS_DROPDOWNLIST | WS_TABSTOP, 0, pad + 96, cy, full_w - 96, 120, ID_COMBO_BLUR_MODE, font);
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
        cy += 30;

        create_ctrl(hinst, hwnd, "STATIC", "Tông kính:", 0, 0, pad, cy + 4, 92, 18, 0, font);
        let ctrl_theme = create_ctrl(hinst, hwnd, "COMBOBOX", "", CBS_DROPDOWNLIST | WS_TABSTOP, 0, pad + 96, cy, full_w - 96, 100, ID_COMBO_THEME, font);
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
        cy += 30;

        create_ctrl(hinst, hwnd, "STATIC", "Độ mờ nền (chế độ Mờ nền sâu):", 0, 0, pad, cy, 240, 18, 0, font);
        let ctrl_lbl_blur_val = create_ctrl(hinst, hwnd, "STATIC", &format!("{} px", cfg.blur_radius), 0, 0, pad + 260, cy, 84, 18, ID_LBL_BLUR_VAL, font_bold);
        cy += 18;
        let ctrl_slider_blur = CreateWindowExW(
            0,
            TRACKBAR_CLASSW,
            null(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            pad,
            cy,
            full_w,
            26,
            hwnd,
            ID_SLIDER_BLUR as HWND,
            hinst,
            null(),
        );
        SendMessageW(ctrl_slider_blur, TBM_SETRANGE, 1, ((36i32 << 16) | 0i32) as LPARAM);
        SendMessageW(ctrl_slider_blur, TBM_SETPOS, 1, cfg.blur_radius.min(36) as LPARAM);
        cy += 28;

        create_ctrl(hinst, hwnd, "STATIC", "Độ phủ màu kính (giữ thấp để thấy blur rõ):", 0, 0, pad, cy, 260, 18, 0, font);
        let ctrl_lbl_tint_val = create_ctrl(hinst, hwnd, "STATIC", &format!("{}%", cfg.tint_pct), 0, 0, pad + 260, cy, 84, 18, ID_LBL_TINT_VAL, font_bold);
        cy += 18;
        let ctrl_slider_tint = CreateWindowExW(
            0,
            TRACKBAR_CLASSW,
            null(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            pad,
            cy,
            full_w,
            26,
            hwnd,
            ID_SLIDER_TINT as HWND,
            hinst,
            null(),
        );
        SendMessageW(ctrl_slider_tint, TBM_SETRANGE, 1, ((85i32 << 16) | 0i32) as LPARAM);
        SendMessageW(ctrl_slider_tint, TBM_SETPOS, 1, cfg.tint_pct.min(85) as LPARAM);
        cy += 32;

        // 4. Sync interval & toggles
        create_ctrl(hinst, hwnd, "STATIC", "Tự đồng bộ mỗi:", 0, 0, pad, cy + 4, 120, 18, 0, font);
        let ctrl_interval = create_ctrl(hinst, hwnd, "COMBOBOX", "", CBS_DROPDOWNLIST | WS_TABSTOP, 0, pad + 124, cy, 110, 100, ID_COMBO_INTERVAL, font);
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
        create_ctrl(hinst, hwnd, "BUTTON", "Về góc phải", WS_TABSTOP, 0, pad + full_w - 102, cy, 102, 24, ID_BTN_RESET_POS, font);
        cy += 30;

        let ctrl_chk_notify = create_ctrl(hinst, hwnd, "BUTTON", "Thông báo cảnh báo Windows (khay hệ thống)", BS_AUTOCHECKBOX | WS_TABSTOP, 0, pad, cy, full_w, 20, ID_CHK_NOTIFY, font);
        SendMessageW(ctrl_chk_notify, BM_SETCHECK, if cfg.notify_enabled { BST_CHECKED } else { BST_UNCHECKED }, 0);
        cy += 22;

        let ctrl_chk_autostart = create_ctrl(hinst, hwnd, "BUTTON", "Khởi động cùng Windows", BS_AUTOCHECKBOX | WS_TABSTOP, 0, pad, cy, full_w, 20, ID_CHK_AUTOSTART, font);
        SendMessageW(ctrl_chk_autostart, BM_SETCHECK, if is_autostart_enabled() { BST_CHECKED } else { BST_UNCHECKED }, 0);
        cy += 22;

        let ctrl_chk_locked = create_ctrl(hinst, hwnd, "BUTTON", "Khóa vị trí kéo thả trên Desktop", BS_AUTOCHECKBOX | WS_TABSTOP, 0, pad, cy, full_w, 20, ID_CHK_LOCKED, font);
        SendMessageW(ctrl_chk_locked, BM_SETCHECK, if cfg.locked { BST_CHECKED } else { BST_UNCHECKED }, 0);
        cy += 26;

        let meta = format!(
            "Bảng tính: {} · Lưu tại: {}",
            cfg.spreadsheet_name.as_deref().unwrap_or("Chưa kết nối"),
            resolve_data_dir().file_name().and_then(|n| n.to_str()).unwrap_or("QLVB_PureWidget_Data")
        );
        create_ctrl(hinst, hwnd, "STATIC", &meta, 0, 0, pad, cy, full_w, 18, 0, font);

        SETTINGS_CTX.with(|cell| {
            *cell.borrow_mut() = Some(SettingsCtx {
                hwnd,
                main_hwnd,
                font,
                font_bold,
                secret_hidden: true,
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
            });
        });

        SetForegroundWindow(hwnd);
    }
}

unsafe fn show_msg(parent: HWND, title: &str, body: &str, err: bool) {
    let t = to_wide_z(title);
    let b = to_wide_z(body);
    MessageBoxW(
        parent,
        b.as_ptr(),
        t.as_ptr(),
        MB_OK | if err { MB_ICONERROR } else { MB_ICONINFORMATION },
    );
}

unsafe extern "system" fn settings_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as isize;
            let code = ((wparam >> 16) & 0xFFFF) as u32;

            SETTINGS_CTX.with(|cell| {
                let mut guard = cell.borrow_mut();
                let Some(ref mut ctx) = *guard else {
                    return;
                };

                match id {
                    ID_BTN_APPLY_BUNDLE => {
                        let raw = get_window_text(ctx.ctrl_bundle);
                        match decode_quick_bundle(&raw) {
                            Ok(decoded) => {
                                ctx.web_app_url = decoded.web_app_url.clone();
                                ctx.secret = decoded.secret.clone();
                                set_text(ctx.ctrl_url, &decoded.web_app_url);
                                set_text(ctx.ctrl_secret, &decoded.secret);
                                set_text(ctx.ctrl_bundle, "");
                                set_text(ctx.ctrl_status, "Đã giải mã! Đang tải dữ liệu Google Sheets...");
                                PostMessageW(ctx.main_hwnd, WM_APP_SETTINGS_SYNC, 0, 0);
                            }
                            Err(e) => {
                                show_msg(hwnd, "Mã cài nhanh không hợp lệ", &e, true);
                            }
                        }
                    }
                    ID_BTN_TOGGLE_SECRET => {
                        ctx.secret_hidden = !ctx.secret_hidden;
                        let style = GetWindowLongPtrW(ctx.ctrl_secret, GWL_STYLE);
                        if ctx.secret_hidden {
                            SetWindowLongPtrW(ctx.ctrl_secret, GWL_STYLE, style | (ES_PASSWORD as isize));
                            SendMessageW(ctx.ctrl_secret, EM_SETPASSWORDCHAR, '*' as WPARAM, 0);
                            set_text(ctx.ctrl_toggle_secret, "Hiện");
                        } else {
                            SetWindowLongPtrW(ctx.ctrl_secret, GWL_STYLE, style & !(ES_PASSWORD as isize));
                            SendMessageW(ctx.ctrl_secret, EM_SETPASSWORDCHAR, 0, 0);
                            set_text(ctx.ctrl_toggle_secret, "Ẩn");
                        }
                        let cur = get_window_text(ctx.ctrl_secret);
                        set_text(ctx.ctrl_secret, &cur);
                    }
                    ID_BTN_SAVE_SYNC => {
                        let url = get_window_text(ctx.ctrl_url).trim().to_string();
                        let sec = get_window_text(ctx.ctrl_secret).trim().to_string();
                        if !is_valid_apps_script_url(&url) {
                            show_msg(hwnd, "URL không hợp lệ", "URL Apps Script phải có dạng https://script.google.com/macros/s/.../exec", true);
                            return;
                        }
                        if sec.is_empty() {
                            show_msg(hwnd, "Thiếu mã bí mật", "Vui lòng nhập SYNC_SECRET.", true);
                            return;
                        }
                        ctx.web_app_url = url;
                        ctx.secret = sec;
                        set_text(ctx.ctrl_status, "Đang đồng bộ từ Google Sheets...");
                        PostMessageW(ctx.main_hwnd, WM_APP_SETTINGS_SYNC, 0, 0);
                    }
                    ID_COMBO_BLUR_MODE if code == CBN_SELCHANGE => {
                        let idx = SendMessageW(ctx.ctrl_blur_mode, CB_GETCURSEL, 0, 0);
                        ctx.blur_mode = match idx {
                            1 => "dwm_blur".to_string(),
                            2 => "acrylic".to_string(),
                            _ => "wallpaper".to_string(),
                        };
                        PostMessageW(ctx.main_hwnd, WM_APP_SETTINGS_VISUAL, 0, 0);
                    }
                    ID_COMBO_THEME if code == CBN_SELCHANGE => {
                        let idx = SendMessageW(ctx.ctrl_theme, CB_GETCURSEL, 0, 0);
                        ctx.theme = match idx {
                            1 => "light".to_string(),
                            2 => "clear".to_string(),
                            _ => "dark".to_string(),
                        };
                        PostMessageW(ctx.main_hwnd, WM_APP_SETTINGS_VISUAL, 0, 0);
                    }
                    ID_COMBO_INTERVAL if code == CBN_SELCHANGE => {
                        let idx = SendMessageW(ctx.ctrl_interval, CB_GETCURSEL, 0, 0);
                        ctx.sync_interval_min = match idx {
                            0 => 5,
                            2 => 15,
                            3 => 30,
                            _ => 10,
                        };
                        PostMessageW(ctx.main_hwnd, WM_APP_SETTINGS_INTERVAL, 0, 0);
                    }
                    ID_CHK_NOTIFY => {
                        ctx.notify_enabled =
                            SendMessageW(ctx.ctrl_chk_notify, BM_GETCHECK, 0, 0) as usize == BST_CHECKED;
                        PostMessageW(ctx.main_hwnd, WM_APP_SETTINGS_VISUAL, 0, 0);
                    }
                    ID_CHK_LOCKED => {
                        ctx.locked =
                            SendMessageW(ctx.ctrl_chk_locked, BM_GETCHECK, 0, 0) as usize == BST_CHECKED;
                        PostMessageW(ctx.main_hwnd, WM_APP_SETTINGS_VISUAL, 0, 0);
                    }
                    ID_CHK_AUTOSTART => {
                        let want =
                            SendMessageW(ctx.ctrl_chk_autostart, BM_GETCHECK, 0, 0) as usize == BST_CHECKED;
                        if let Err(e) = set_autostart_enabled(want) {
                            show_msg(hwnd, "Không đổi được khởi động cùng Windows", &e, true);
                            SendMessageW(
                                ctx.ctrl_chk_autostart,
                                BM_SETCHECK,
                                if is_autostart_enabled() { BST_CHECKED } else { BST_UNCHECKED },
                                0,
                            );
                        }
                    }
                    ID_BTN_RESET_POS => {
                        PostMessageW(ctx.main_hwnd, WM_APP_SETTINGS_RESET_POS, 0, 0);
                        set_text(ctx.ctrl_status, "Đã đưa lịch về góc phải phía trên màn hình (8×7 cm).");
                    }
                    _ => {}
                }
            });
            0
        }
        WM_HSCROLL => {
            SETTINGS_CTX.with(|cell| {
                let mut guard = cell.borrow_mut();
                let Some(ref mut ctx) = *guard else {
                    return;
                };
                let src = lparam as HWND;
                if src == ctx.ctrl_slider_blur {
                    let pos = SendMessageW(ctx.ctrl_slider_blur, TBM_GETPOS, 0, 0).clamp(0, 36) as u32;
                    ctx.blur_radius = pos;
                    set_text(ctx.ctrl_lbl_blur_val, &format!("{} px", pos));
                    PostMessageW(ctx.main_hwnd, WM_APP_SETTINGS_VISUAL, 0, 0);
                } else if src == ctx.ctrl_slider_tint {
                    let pos = SendMessageW(ctx.ctrl_slider_tint, TBM_GETPOS, 0, 0).clamp(0, 85) as u8;
                    ctx.tint_pct = pos;
                    set_text(ctx.ctrl_lbl_tint_val, &format!("{}%", pos));
                    PostMessageW(ctx.main_hwnd, WM_APP_SETTINGS_VISUAL, 0, 0);
                }
            });
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            SETTINGS_CTX.with(|cell| {
                if let Some(ctx) = cell.borrow_mut().take() {
                    if !ctx.font.is_null() {
                        DeleteObject(ctx.font as _);
                    }
                    if !ctx.font_bold.is_null() {
                        DeleteObject(ctx.font_bold as _);
                    }
                }
            });
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
