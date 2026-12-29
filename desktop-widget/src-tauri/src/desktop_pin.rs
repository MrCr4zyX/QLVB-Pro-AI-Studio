use tauri::WebviewWindow;

#[cfg(target_os = "windows")]
mod win_impl {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use tauri::WebviewWindow;
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, BOOL, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, LRESULT,
        WPARAM,
    };
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW, DWMWCP_ROUND,
    };
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
        HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ,
    };
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallWindowProcW, EnumWindows, FindWindowExW, FindWindowW, GetWindowLongPtrW, IsIconic,
        IsWindowVisible, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWLP_HWNDPARENT,
        GWLP_WNDPROC, GWL_EXSTYLE, HWND_BOTTOM, SC_MINIMIZE, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SWP_NOZORDER, SW_SHOWNOACTIVATE, WINDOWPOS, WM_SHOWWINDOW, WM_SYSCOMMAND,
        WM_WINDOWPOSCHANGING, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };

    const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const RUN_VALUE_NAME: &str = "QLVB_PRO_DesktopWidget";

    static ORIG_WNDPROC: AtomicIsize = AtomicIsize::new(0);
    static DESKTOP_PIN_ACTIVE: AtomicBool = AtomicBool::new(true);
    static USER_HIDDEN: AtomicBool = AtomicBool::new(false);

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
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

    const INSTANCE_MUTEX_NAME: &str = "Local\\QLVB_PRO_DesktopWidget_SingleInstance";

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

        // On Windows 10 / older Windows 11, SHELLDLL_DefView often lives under a WorkerW host.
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

    unsafe extern "system" fn desktop_widget_wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if DESKTOP_PIN_ACTIVE.load(Ordering::SeqCst) {
            if msg == WM_WINDOWPOSCHANGING && lparam != 0 {
                let wp = lparam as *mut WINDOWPOS;
                if !wp.is_null() && ((*wp).flags & SWP_NOZORDER) == 0 {
                    (*wp).hwndInsertAfter = HWND_BOTTOM;
                }
            } else if msg == WM_SYSCOMMAND && (wparam & 0xFFF0) == (SC_MINIMIZE as usize) {
                // Prevent Win+M / Win+D minimize from hiding the desktop gadget
                return 0;
            } else if msg == WM_SHOWWINDOW && wparam == 0 && !USER_HIDDEN.load(Ordering::SeqCst) {
                // Prevent OS "Show Desktop" hide while user has not explicitly hidden to tray
                return 0;
            }
        }

        let orig = ORIG_WNDPROC.load(Ordering::SeqCst);
        if orig != 0 {
            let prev_fn: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT =
                std::mem::transmute(orig as usize);
            CallWindowProcW(Some(prev_fn), hwnd, msg, wparam, lparam)
        } else {
            0
        }
    }

    pub fn pin_to_desktop(window: &WebviewWindow) {
        let Ok(tauri_hwnd) = window.hwnd() else {
            return;
        };
        let hwnd = tauri_hwnd.0 as HWND;
        if hwnd.is_null() {
            return;
        }

        DESKTOP_PIN_ACTIVE.store(true, Ordering::SeqCst);
        USER_HIDDEN.store(false, Ordering::SeqCst);

        unsafe {
            // 1. Hide from Taskbar & Alt+Tab (ToolWindow style)
            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let next_ex =
                (ex_style | (WS_EX_TOOLWINDOW as isize)) & !(WS_EX_APPWINDOW as isize);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next_ex);

            // 2. Attach ownership to Desktop shell host (Progman/WorkerW with SHELLDLL_DefView)
            //    so Win+D ("Show Desktop") keeps the widget visible on the wallpaper
            //    while preserving DWM Acrylic blur and full WebView2 input.
            let owner = find_desktop_shell_owner();
            if !owner.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, owner as isize);
            }

            // 3. Apply native Windows 11 rounded corners when supported
            let corner_pref: u32 = DWMWCP_ROUND as u32;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&corner_pref as *const u32) as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );

            // 4. Install lightweight WndProc subclass to clamp Z-order to desktop layer & block OS minimize
            if ORIG_WNDPROC.load(Ordering::SeqCst) == 0 {
                let prev = SetWindowLongPtrW(
                    hwnd,
                    GWLP_WNDPROC,
                    desktop_widget_wndproc as usize as isize,
                );
                if prev != 0 {
                    ORIG_WNDPROC.store(prev, Ordering::SeqCst);
                }
            }

            // 5. Place cleanly at the desktop layer without stealing focus
            SetWindowPos(
                hwnd,
                HWND_BOTTOM,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    pub fn keep_alive_on_desktop(window: &WebviewWindow) {
        if !DESKTOP_PIN_ACTIVE.load(Ordering::SeqCst) || USER_HIDDEN.load(Ordering::SeqCst) {
            return;
        }
        let Ok(tauri_hwnd) = window.hwnd() else {
            return;
        };
        let hwnd = tauri_hwnd.0 as HWND;
        if hwnd.is_null() {
            return;
        }

        // Must be called on the UI thread (see lib.rs run_on_main_thread).
        // Only intervene if the OS actually hid/minimized the widget so dropdowns and Acrylic don't flicker.
        unsafe {
            if IsIconic(hwnd) != 0 || IsWindowVisible(hwnd) == 0 {
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                SetWindowPos(
                    hwnd,
                    HWND_BOTTOM,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }

    pub fn set_user_hidden(hidden: bool) {
        USER_HIDDEN.store(hidden, Ordering::SeqCst);
    }

    pub fn apply_glass_effect(
        window: &WebviewWindow,
        theme: &str,
        opacity_pct: u8,
        blur_mode: &str,
    ) {
        let _ = window_vibrancy::clear_acrylic(window);
        let _ = window_vibrancy::clear_blur(window);

        let hwnd_opt = window
            .hwnd()
            .ok()
            .map(|h| h.0 as HWND)
            .filter(|h| !h.is_null());

        // Reset Win11 system backdrop before applying a new mode so APIs never conflict
        if let Some(hwnd) = hwnd_opt {
            unsafe {
                let none_backdrop: i32 = DWMSBT_NONE;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_SYSTEMBACKDROP_TYPE as u32,
                    (&none_backdrop as *const i32) as *const c_void,
                    std::mem::size_of::<i32>() as u32,
                );
            }
        }

        // Map slider (10..=100) to subtle frost tint alpha so the blurred wallpaper stays strong
        // instead of getting buried under a nearly solid opaque rectangle.
        let t = (opacity_pct.clamp(10, 100) as f32 - 10.0) / 90.0;
        let lerp_alpha = |min_a: f32, max_a: f32| -> u8 {
            (min_a + t * (max_a - min_a)).round().clamp(0.0, 255.0) as u8
        };

        let tint = match theme {
            "light" => (238, 245, 255, lerp_alpha(30.0, 128.0)),
            "clear" => (12, 20, 36, lerp_alpha(12.0, 56.0)),
            _ => (10, 16, 30, lerp_alpha(26.0, 122.0)),
        };

        if blur_mode == "acrylic" {
            let mut dwm_applied = false;
            if let Some(hwnd) = hwnd_opt {
                unsafe {
                    let dark_mode: i32 = if theme == "light" { 0 } else { 1 };
                    let _ = DwmSetWindowAttribute(
                        hwnd,
                        DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                        (&dark_mode as *const i32) as *const c_void,
                        std::mem::size_of::<i32>() as u32,
                    );
                    let acrylic_backdrop: i32 = DWMSBT_TRANSIENTWINDOW;
                    let hr = DwmSetWindowAttribute(
                        hwnd,
                        DWMWA_SYSTEMBACKDROP_TYPE as u32,
                        (&acrylic_backdrop as *const i32) as *const c_void,
                        std::mem::size_of::<i32>() as u32,
                    );
                    dwm_applied = hr == 0;
                }
            }
            if !dwm_applied {
                if window_vibrancy::apply_acrylic(window, Some(tint)).is_err() {
                    let _ = window_vibrancy::apply_blur(window, Some(tint));
                }
            }
            return;
        }

        // Default "deep": raw Gaussian behind-window blur (ACCENT_ENABLE_BLURBEHIND) —
        // strongest frosted blur effect available on Windows 10/11 for a stationary desktop gadget.
        if window_vibrancy::apply_blur(window, Some(tint)).is_err() {
            let _ = window_vibrancy::apply_acrylic(window, Some(tint));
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
                return Err(format!(
                    "Không mở được khóa khởi động Windows Registry (mã lỗi {})",
                    open_status
                ));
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
                    Err(format!("Không ghi được khóa khởi động (mã lỗi {})", status))
                }
            } else {
                let status = RegDeleteValueW(hkey, value_name.as_ptr());
                // 2 = ERROR_FILE_NOT_FOUND (already removed)
                if status == 0 || status == 2 {
                    Ok(())
                } else {
                    Err(format!("Không xóa được khóa khởi động (mã lỗi {})", status))
                }
            };

            RegCloseKey(hkey);
            result
        }
    }
}

pub fn pin_to_desktop(window: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    win_impl::pin_to_desktop(window);
    #[cfg(not(target_os = "windows"))]
    let _ = window;
}

pub fn keep_alive_on_desktop(window: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    win_impl::keep_alive_on_desktop(window);
    #[cfg(not(target_os = "windows"))]
    let _ = window;
}

pub fn set_user_hidden(hidden: bool) {
    #[cfg(target_os = "windows")]
    win_impl::set_user_hidden(hidden);
    #[cfg(not(target_os = "windows"))]
    let _ = hidden;
}

pub fn apply_glass_effect(
    window: &WebviewWindow,
    theme: &str,
    opacity_pct: u8,
    blur_mode: &str,
) {
    #[cfg(target_os = "windows")]
    win_impl::apply_glass_effect(window, theme, opacity_pct, blur_mode);
    #[cfg(not(target_os = "windows"))]
    let _ = (window, theme, opacity_pct, blur_mode);
}

pub fn is_autostart_enabled() -> bool {
    #[cfg(target_os = "windows")]
    {
        win_impl::is_autostart_enabled()
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

#[cfg(target_os = "windows")]
pub use win_impl::SingleInstanceGuard;

#[cfg(not(target_os = "windows"))]
pub struct SingleInstanceGuard;

pub fn try_acquire_single_instance() -> Option<SingleInstanceGuard> {
    #[cfg(target_os = "windows")]
    {
        win_impl::try_acquire_single_instance()
    }
    #[cfg(not(target_os = "windows"))]
    {
        Some(SingleInstanceGuard)
    }
}

pub fn set_autostart_enabled(enable: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        win_impl::set_autostart_enabled(enable)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = enable;
        Ok(())
    }
}
