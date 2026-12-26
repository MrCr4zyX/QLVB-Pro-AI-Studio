use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, BOOL, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM,
};
use windows_sys::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMSBT_NONE,
    DWMSBT_TRANSIENTWINDOW, DWMWCP_ROUND,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ,
};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Controls::MARGINS;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, FindWindowW, GetClassNameW, GetForegroundWindow,
    GetWindowLongPtrW, IsIconic, IsWindowVisible, PostMessageW, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, GWLP_HWNDPARENT, GWL_EXSTYLE, HWND_BOTTOM, HWND_NOTOPMOST, HWND_TOPMOST,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    SW_SHOWNOACTIVATE, WM_APP, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
};

const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE_NAME: &str = "QLVB_PRO_PureDesktopWidget";
const INSTANCE_MUTEX_NAME: &str = "Local\\QLVB_PRO_PureDesktopWidget_SingleInstance";

pub const WM_APP_DESKTOP_SYNC: u32 = WM_APP + 3;

const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
const WINEVENT_SKIPOWNPROCESS: u32 = 0x0002;
const OBJID_WINDOW: i32 = 0;

type WinEventProc = Option<
    unsafe extern "system" fn(
        h_win_event_hook: isize,
        event: u32,
        hwnd: HWND,
        id_object: i32,
        id_child: i32,
        id_event_thread: u32,
        dwms_event_time: u32,
    ),
>;

#[link(name = "user32")]
extern "system" {
    fn SetWinEventHook(
        event_min: u32,
        event_max: u32,
        hmod_win_event_proc: isize,
        pfn_win_event_proc: WinEventProc,
        id_process: u32,
        id_thread: u32,
        dw_flags: u32,
    ) -> isize;
    fn UnhookWinEvent(h_win_event_hook: isize) -> BOOL;
}

static USER_HIDDEN: AtomicBool = AtomicBool::new(false);
static SHOW_DESKTOP_ACTIVE: AtomicBool = AtomicBool::new(false);
static ALLOW_ZORDER_OVERRIDE: AtomicBool = AtomicBool::new(false);
static WIN_EVENT_HOOK: AtomicIsize = AtomicIsize::new(0);
static WATCHED_HWND: AtomicIsize = AtomicIsize::new(0);

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub struct SingleInstanceGuard(HANDLE);

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

pub fn try_acquire_single_instance() -> Option<SingleInstanceGuard> {
    unsafe {
        let name = to_wide(INSTANCE_MUTEX_NAME);
        let handle = CreateMutexW(null(), 1, name.as_ptr());
        if handle.is_null() {
            return Some(SingleInstanceGuard(null_mut()));
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(handle);
            return None;
        }
        Some(SingleInstanceGuard(handle))
    }
}

unsafe extern "system" fn enum_find_defview_host(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let defview_class = to_wide("SHELLDLL_DefView");
    let defview = FindWindowExW(hwnd, null_mut(), defview_class.as_ptr(), null());
    if !defview.is_null() {
        let out = lparam as *mut HWND;
        if !out.is_null() {
            *out = hwnd;
        }
        return 0;
    }
    1
}

unsafe fn find_desktop_shell_owner() -> HWND {
    let progman_class = to_wide("Progman");
    let progman = FindWindowW(progman_class.as_ptr(), null());
    let defview_class = to_wide("SHELLDLL_DefView");

    if !progman.is_null() {
        let direct = FindWindowExW(progman, null_mut(), defview_class.as_ptr(), null());
        if !direct.is_null() {
            return progman;
        }
    }

    let mut host: HWND = null_mut();
    EnumWindows(
        Some(enum_find_defview_host),
        (&mut host as *mut HWND) as LPARAM,
    );
    if !host.is_null() {
        host
    } else {
        progman
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ForegroundKind {
    Desktop,
    Keep,
    App,
}

unsafe fn window_class_name(hwnd: HWND) -> String {
    if hwnd.is_null() {
        return String::new();
    }
    let mut buf = [0u16; 128];
    let len = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

unsafe fn classify_foreground(fg: HWND, widget_hwnd: HWND) -> ForegroundKind {
    if fg.is_null() || fg == widget_hwnd {
        return ForegroundKind::Keep;
    }
    let cls = window_class_name(fg);
    match cls.as_str() {
        "Progman" | "WorkerW" => ForegroundKind::Desktop,
        "Shell_TrayWnd"
        | "Shell_SecondaryTrayWnd"
        | "NotifyIconOverflowWindow"
        | "XamlExplorerHostIslandWindow"
        | "Windows.UI.Core.CoreWindow"
        | "TaskListThumbnailWnd"
        | "TopLevelWindowForOverflowXamlIsland" => ForegroundKind::Keep,
        _ => ForegroundKind::App,
    }
}

unsafe fn set_window_zorder(hwnd: HWND, insert_after: HWND, extra_flags: u32) {
    ALLOW_ZORDER_OVERRIDE.store(true, Ordering::SeqCst);
    SetWindowPos(
        hwnd,
        insert_after,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | extra_flags,
    );
    ALLOW_ZORDER_OVERRIDE.store(false, Ordering::SeqCst);
}

unsafe extern "system" fn win_event_proc(
    _h_win_event_hook: isize,
    event: u32,
    _hwnd: HWND,
    id_object: i32,
    _id_child: i32,
    _id_event_thread: u32,
    _dwms_event_time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND && id_object == OBJID_WINDOW {
        let target = WATCHED_HWND.load(Ordering::SeqCst);
        if target != 0 && !USER_HIDDEN.load(Ordering::SeqCst) {
            PostMessageW(target as HWND, WM_APP_DESKTOP_SYNC, 0, 0);
        }
    }
}

pub fn install_desktop_event_hook(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    WATCHED_HWND.store(hwnd as isize, Ordering::SeqCst);
    if WIN_EVENT_HOOK.load(Ordering::SeqCst) != 0 {
        return;
    }
    unsafe {
        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            0,
            Some(win_event_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        if hook != 0 {
            WIN_EVENT_HOOK.store(hook, Ordering::SeqCst);
        }
    }
}

pub fn uninstall_desktop_event_hook() {
    WATCHED_HWND.store(0, Ordering::SeqCst);
    let hook = WIN_EVENT_HOOK.swap(0, Ordering::SeqCst);
    if hook != 0 {
        unsafe {
            UnhookWinEvent(hook);
        }
    }
}

pub fn should_preserve_zorder() -> bool {
    ALLOW_ZORDER_OVERRIDE.load(Ordering::SeqCst) || SHOW_DESKTOP_ACTIVE.load(Ordering::SeqCst)
}

pub fn pin_to_desktop(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    USER_HIDDEN.store(false, Ordering::SeqCst);
    SHOW_DESKTOP_ACTIVE.store(false, Ordering::SeqCst);

    unsafe {
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let next_ex = (ex_style | (WS_EX_TOOLWINDOW as isize)) & !(WS_EX_APPWINDOW as isize);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next_ex);

        let owner = find_desktop_shell_owner();
        if !owner.is_null() {
            SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, owner as isize);
        }

        let corner_pref: u32 = DWMWCP_ROUND as u32;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&corner_pref as *const u32) as *const c_void,
            std::mem::size_of::<u32>() as u32,
        );

        set_window_zorder(hwnd, HWND_BOTTOM, 0);
        sync_desktop_zorder(hwnd);
    }
}

/// Automatically brings the widget back above the desktop when Show Desktop (Win+D / Win+M / corner button)
/// is active, and cleanly returns it behind normal windows as soon as any regular app takes focus.
pub fn sync_desktop_zorder(hwnd: HWND) {
    if hwnd.is_null() || USER_HIDDEN.load(Ordering::SeqCst) {
        return;
    }
    unsafe {
        let fg = GetForegroundWindow();
        match classify_foreground(fg, hwnd) {
            ForegroundKind::Desktop => {
                SHOW_DESKTOP_ACTIVE.store(true, Ordering::SeqCst);
                // Temporarily detach desktop owner so Win 11 24H2 Raised Desktop cannot pull the widget behind WorkerW.
                if GetWindowLongPtrW(hwnd, GWLP_HWNDPARENT) != 0 {
                    SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, 0);
                }
                if IsIconic(hwnd) != 0 || IsWindowVisible(hwnd) == 0 {
                    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                }
                set_window_zorder(hwnd, HWND_TOPMOST, SWP_SHOWWINDOW);
            }
            ForegroundKind::Keep => {
                if SHOW_DESKTOP_ACTIVE.load(Ordering::SeqCst) {
                    if IsIconic(hwnd) != 0 || IsWindowVisible(hwnd) == 0 {
                        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    }
                    set_window_zorder(hwnd, HWND_TOPMOST, SWP_SHOWWINDOW);
                }
            }
            ForegroundKind::App => {
                let was_desktop = SHOW_DESKTOP_ACTIVE.swap(false, Ordering::SeqCst);
                let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                let is_topmost = (ex_style & (WS_EX_TOPMOST as isize)) != 0;
                if was_desktop || is_topmost {
                    set_window_zorder(hwnd, HWND_NOTOPMOST, 0);
                    let owner = find_desktop_shell_owner();
                    if !owner.is_null() {
                        SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, owner as isize);
                    }
                    set_window_zorder(hwnd, HWND_BOTTOM, 0);
                }
            }
        }
    }
}

pub fn keep_alive_on_desktop(hwnd: HWND) {
    if hwnd.is_null() || USER_HIDDEN.load(Ordering::SeqCst) {
        return;
    }
    sync_desktop_zorder(hwnd);
    if SHOW_DESKTOP_ACTIVE.load(Ordering::SeqCst) {
        return;
    }
    unsafe {
        if IsIconic(hwnd) != 0 || IsWindowVisible(hwnd) == 0 {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            set_window_zorder(hwnd, HWND_BOTTOM, 0);
        }
    }
}

pub fn set_user_hidden(hidden: bool) {
    USER_HIDDEN.store(hidden, Ordering::SeqCst);
    if hidden {
        SHOW_DESKTOP_ACTIVE.store(false, Ordering::SeqCst);
    }
}

pub fn is_user_hidden() -> bool {
    USER_HIDDEN.load(Ordering::SeqCst)
}

#[repr(C)]
struct AccentPolicy {
    accent_state: u32,
    accent_flags: u32,
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct WindowCompositionAttribData {
    attrib: u32,
    pv_data: *mut c_void,
    cb_data: usize,
}

const WCA_ACCENT_POLICY: u32 = 19;
const ACCENT_DISABLED: u32 = 0;
const ACCENT_ENABLE_BLURBEHIND: u32 = 3;

unsafe fn set_accent_policy(hwnd: HWND, state: u32, gradient_abgr: u32) -> bool {
    let user32_name = to_wide("user32.dll");
    let hmod = GetModuleHandleW(user32_name.as_ptr());
    if hmod.is_null() {
        return false;
    }
    let Some(proc_addr) = GetProcAddress(hmod, b"SetWindowCompositionAttribute\0".as_ptr()) else {
        return false;
    };
    let func: unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> BOOL =
        std::mem::transmute(proc_addr);

    let mut policy = AccentPolicy {
        accent_state: state,
        accent_flags: if state == ACCENT_DISABLED { 0 } else { 2 },
        gradient_color: gradient_abgr,
        animation_id: 0,
    };
    let mut data = WindowCompositionAttribData {
        attrib: WCA_ACCENT_POLICY,
        pv_data: (&mut policy as *mut AccentPolicy) as *mut c_void,
        cb_data: std::mem::size_of::<AccentPolicy>(),
    };
    func(hwnd, &mut data) != 0
}

/// Configure window composition cleanly between custom Gaussian wallpaper blur (WS_EX_LAYERED)
/// and live Windows DWM Blur/Acrylic (non-layered with DwmExtendFrameIntoClientArea).
pub fn apply_window_backdrop(hwnd: HWND, blur_mode: &str, theme: &str) {
    if hwnd.is_null() {
        return;
    }
    unsafe {
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        match blur_mode {
            "dwm_blur" => {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex_style & !(WS_EX_LAYERED as isize));
                let margins = MARGINS {
                    cxLeftWidth: -1,
                    cxRightWidth: -1,
                    cyTopHeight: -1,
                    cyBottomHeight: -1,
                };
                let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
                let none_bg: i32 = DWMSBT_NONE;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_SYSTEMBACKDROP_TYPE as u32,
                    (&none_bg as *const i32) as *const c_void,
                    std::mem::size_of::<i32>() as u32,
                );
                let _ = set_accent_policy(hwnd, ACCENT_ENABLE_BLURBEHIND, 0);
            }
            "acrylic" => {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex_style & !(WS_EX_LAYERED as isize));
                let margins = MARGINS {
                    cxLeftWidth: -1,
                    cxRightWidth: -1,
                    cyTopHeight: -1,
                    cyBottomHeight: -1,
                };
                let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
                let _ = set_accent_policy(hwnd, ACCENT_DISABLED, 0);

                let dark: i32 = if theme == "light" { 0 } else { 1 };
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                    (&dark as *const i32) as *const c_void,
                    std::mem::size_of::<i32>() as u32,
                );
                let acrylic: i32 = DWMSBT_TRANSIENTWINDOW;
                let hr = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_SYSTEMBACKDROP_TYPE as u32,
                    (&acrylic as *const i32) as *const c_void,
                    std::mem::size_of::<i32>() as u32,
                );
                if hr != 0 {
                    let _ = set_accent_policy(hwnd, ACCENT_ENABLE_BLURBEHIND, 0);
                }
            }
            _ => {
                // "wallpaper": custom TRUE Gaussian blur rendered straight into WS_EX_LAYERED canvas
                let _ = set_accent_policy(hwnd, ACCENT_DISABLED, 0);
                let none_bg: i32 = DWMSBT_NONE;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_SYSTEMBACKDROP_TYPE as u32,
                    (&none_bg as *const i32) as *const c_void,
                    std::mem::size_of::<i32>() as u32,
                );
                let margins = MARGINS {
                    cxLeftWidth: 0,
                    cxRightWidth: 0,
                    cyTopHeight: 0,
                    cyBottomHeight: 0,
                };
                let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex_style | (WS_EX_LAYERED as isize));
            }
        }
        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

pub fn is_autostart_enabled() -> bool {
    unsafe {
        let subkey = to_wide(RUN_SUBKEY);
        let value_name = to_wide(RUN_VALUE_NAME);
        let mut hkey: HKEY = null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_READ,
            &mut hkey,
        ) != 0
        {
            return false;
        }
        let exists = RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            null(),
            null_mut(),
            null_mut(),
            null_mut(),
        ) == 0;
        RegCloseKey(hkey);
        exists
    }
}

pub fn set_autostart_enabled(enable: bool) -> Result<(), String> {
    let exe_path = std::env::current_exe()
        .map_err(|e| format!("Không xác định được đường dẫn file chạy: {}", e))?;
    let quoted = format!("\"{}\"", exe_path.display());

    unsafe {
        let subkey = to_wide(RUN_SUBKEY);
        let value_name = to_wide(RUN_VALUE_NAME);
        let mut hkey: HKEY = null_mut();
        let open_status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        );
        if open_status != 0 {
            return Err(format!("Không mở được Registry (mã lỗi {})", open_status));
        }

        let result = if enable {
            let wide_val = to_wide(&quoted);
            let byte_len = (wide_val.len() * std::mem::size_of::<u16>()) as u32;
            let status = RegSetValueExW(
                hkey,
                value_name.as_ptr(),
                0,
                REG_SZ,
                wide_val.as_ptr() as *const u8,
                byte_len,
            );
            if status == 0 {
                Ok(())
            } else {
                Err(format!("Không ghi được khóa khởi động (mã {})", status))
            }
        } else {
            let status = RegDeleteValueW(hkey, value_name.as_ptr());
            if status == 0 || status == 2 {
                Ok(())
            } else {
                Err(format!("Không xóa được khóa khởi động (mã {})", status))
            }
        };

        RegCloseKey(hkey);
        result
    }
}
