use chrono::{DateTime, Datelike, Duration as ChronoDuration, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;
use url::Url;

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopConfig {
    pub close_to_tray: bool,
    pub unload_webview_on_hide: bool,
    pub notify_enabled: bool,
    #[serde(default = "default_true")]
    pub notify_on_startup: bool,
    pub bg_sync_enabled: bool,
    pub bg_sync_interval_min: u32,
    pub web_app_url: String,
    pub secret: String,
    pub last_revision: u64,
    pub spreadsheet_name: Option<String>,
    pub last_synced_at: Option<String>,
    pub last_slot_notified: Option<String>,
    pub last_backup_slot_notified: Option<String>,
    pub tray_hint_shown: bool,
}

impl Default for DesktopConfig {
    fn default() -> Self {
        Self {
            close_to_tray: true,
            unload_webview_on_hide: true,
            notify_enabled: true,
            notify_on_startup: true,
            bg_sync_enabled: true,
            bg_sync_interval_min: 15,
            web_app_url: String::new(),
            secret: String::new(),
            last_revision: 0,
            spreadsheet_name: None,
            last_synced_at: None,
            last_slot_notified: None,
            last_backup_slot_notified: None,
            tray_hint_shown: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DueAlertItem {
    pub id: String,
    pub due_date: String,
    pub doc_code: String,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DesktopBgState {
    pub overdue_count: usize,
    pub urgent_today_count: usize,
    pub soon_7_count: usize,
    pub total_alerts_count: usize,
    pub due_alerts: Vec<DueAlertItem>,
    pub last_backup_at: Option<String>,
    pub updated_at: Option<String>,
}

pub fn resolve_data_dir() -> PathBuf {
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            let portable_dir = exe_dir.join("QLVB_Desktop_Data");
            if fs::create_dir_all(&portable_dir).is_ok() {
                let probe = portable_dir.join(".write_probe");
                if fs::write(&probe, b"ok").is_ok() {
                    let _ = fs::remove_file(&probe);
                    return portable_dir;
                }
            }
        }
    }

    if let Ok(appdata) = std::env::var("APPDATA") {
        let dir = PathBuf::from(appdata).join("QLVB_PRO_Desktop");
        let _ = fs::create_dir_all(&dir);
        return dir;
    }

    let fallback = std::env::temp_dir().join("QLVB_PRO_Desktop");
    let _ = fs::create_dir_all(&fallback);
    fallback
}

pub fn load_config() -> DesktopConfig {
    let path = resolve_data_dir().join("qlvb_desktop_config.json");
    match fs::read_to_string(path) {
        Ok(raw) => serde_json::from_str::<DesktopConfig>(&raw).unwrap_or_default(),
        Err(_) => DesktopConfig::default(),
    }
}

pub fn save_config(cfg: &DesktopConfig) -> Result<(), String> {
    let path = resolve_data_dir().join("qlvb_desktop_config.json");
    let body = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Lỗi tuần tự hóa cấu hình Desktop: {}", e))?;
    fs::write(path, body).map_err(|e| format!("Không thể lưu cấu hình Desktop: {}", e))
}

pub fn load_bg_state() -> DesktopBgState {
    let path = resolve_data_dir().join("qlvb_desktop_bg_state.json");
    match fs::read_to_string(path) {
        Ok(raw) => serde_json::from_str::<DesktopBgState>(&raw).unwrap_or_default(),
        Err(_) => DesktopBgState::default(),
    }
}

pub fn save_bg_state(state: &DesktopBgState) -> Result<(), String> {
    let path = resolve_data_dir().join("qlvb_desktop_bg_state.json");
    let body = serde_json::to_string(state)
        .map_err(|e| format!("Lỗi tuần tự hóa trạng thái nền: {}", e))?;
    fs::write(path, body).map_err(|e| format!("Không thể lưu trạng thái nền: {}", e))
}

pub fn is_valid_apps_script_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    let Ok(parsed) = Url::parse(trimmed) else {
        return false;
    };
    if parsed.scheme() != "https" || parsed.host_str() != Some("script.google.com") {
        return false;
    }
    let segments: Vec<&str> = parsed.path().split('/').filter(|s| !s.is_empty()).collect();
    match segments.as_slice() {
        ["macros", "s", id, "exec"] => is_valid_script_id(id),
        ["macros", "u", idx, "s", id, "exec"] => {
            !idx.is_empty() && idx.chars().all(|c| c.is_ascii_digit()) && is_valid_script_id(id)
        }
        _ => false,
    }
}

fn is_valid_script_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn value_to_trimmed(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn normalize_iso_day(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let bytes = s.as_bytes();
    if s.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[..4].iter().all(|b| b.is_ascii_digit())
        && bytes[5..7].iter().all(|b| b.is_ascii_digit())
        && bytes[8..10].iter().all(|b| b.is_ascii_digit())
    {
        return Some(s.to_string());
    }
    if s.contains('T') {
        if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
            let d = dt.with_timezone(&Local).date_naive();
            return Some(format!("{:04}-{:02}-{:02}", d.year(), d.month(), d.day()));
        }
        if s.len() >= 10 {
            return normalize_iso_day(&s[..10]);
        }
    }
    let parts: Vec<&str> = s.split('/').collect();
    if parts.len() == 3
        && parts[2].len() == 4
        && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
    {
        if let (Ok(d), Ok(m), Ok(y)) = (
            parts[0].parse::<u32>(),
            parts[1].parse::<u32>(),
            parts[2].parse::<i32>(),
        ) {
            if (1..=12).contains(&m) && (1..=31).contains(&d) {
                return Some(format!("{:04}-{:02}-{:02}", y, m, d));
            }
        }
    }
    None
}

pub fn format_iso(d: NaiveDate) -> String {
    format!("{:04}-{:02}-{:02}", d.year(), d.month(), d.day())
}

pub fn recompute_counts_for_today(bg_state: &mut DesktopBgState, today: NaiveDate) {
    if bg_state.due_alerts.is_empty() {
        return;
    }
    let today_iso = format_iso(today);
    let plus7_iso = format_iso(today + ChronoDuration::days(7));
    let plus30_iso = format_iso(today + ChronoDuration::days(30));

    let mut overdue = 0usize;
    let mut urgent_today = 0usize;
    let mut soon7 = 0usize;
    let mut total = 0usize;

    for item in &bg_state.due_alerts {
        if item.due_date.as_str() <= plus30_iso.as_str() {
            total += 1;
            if item.due_date.as_str() < today_iso.as_str() {
                overdue += 1;
            } else if item.due_date == today_iso {
                urgent_today += 1;
            }
            if item.due_date.as_str() >= today_iso.as_str()
                && item.due_date.as_str() <= plus7_iso.as_str()
            {
                soon7 += 1;
            }
        }
    }

    bg_state.overdue_count = overdue;
    bg_state.urgent_today_count = urgent_today;
    bg_state.soon_7_count = soon7;
    bg_state.total_alerts_count = total;
}

pub struct SheetBgPullOutcome {
    pub updated: bool,
    pub revision: u64,
    pub spreadsheet_name: Option<String>,
    pub bg_state: DesktopBgState,
}

pub fn pull_alerts_from_google_sheet(
    web_app_url: &str,
    secret: &str,
    prev_revision: u64,
    prev_backup_at: Option<String>,
) -> Result<SheetBgPullOutcome, String> {
    let clean_url = web_app_url.trim();
    if !is_valid_apps_script_url(clean_url) {
        return Err("URL Apps Script không hợp lệ.".to_string());
    }
    let clean_secret = secret.trim();
    if clean_secret.is_empty() {
        return Err("Chưa có Mã bí mật SYNC_SECRET.".to_string());
    }

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| format!("Lỗi khởi tạo HTTP: {}", e))?;

    let body = serde_json::to_string(&json!({
        "action": "pull",
        "secret": clean_secret
    }))
    .map_err(|e| format!("Lỗi tạo yêu cầu đồng bộ: {}", e))?;

    let resp = client
        .post(clean_url)
        .header("Content-Type", "text/plain;charset=utf-8")
        .body(body)
        .send()
        .map_err(|e| format!("Lỗi kết nối Google Sheets: {}", e))?;

    let text = resp
        .text()
        .map_err(|e| format!("Lỗi đọc phản hồi Google Sheets: {}", e))?;

    let parsed: Value = serde_json::from_str(&text)
        .map_err(|_| "Phản hồi Apps Script không phải JSON hợp lệ.".to_string())?;

    if !parsed.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        let err = parsed
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("Không thể đồng bộ Google Sheets");
        return Err(err.to_string());
    }

    let revision = parsed.get("revision").and_then(|v| v.as_u64()).unwrap_or(0);
    let spreadsheet_name = parsed
        .get("spreadsheetName")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let data = parsed.get("data").cloned().unwrap_or(Value::Null);

    // Build doc lookup map
    let mut doc_map: HashMap<String, (String, String)> = HashMap::new();
    if let Some(docs) = data.get("VAN_BAN").and_then(|v| v.as_array()) {
        for row in docs {
            let id = value_to_trimmed(row.get("id"));
            if id.is_empty() {
                continue;
            }
            let num = value_to_trimmed(row.get("number"));
            let sym = value_to_trimmed(row.get("symbol"));
            let code = match (num.is_empty(), sym.is_empty()) {
                (false, false) => format!("{}/{}", num, sym),
                (false, true) => num,
                (true, false) => sym,
                (true, true) => id.clone(),
            };
            let summary = value_to_trimmed(row.get("summary"));
            doc_map.insert(id, (code, summary));
        }
    }

    // Build schedule lookup map
    let mut sched_map: HashMap<String, (String, String, String)> = HashMap::new();
    if let Some(scheds) = data.get("LICH_BAO_CAO").and_then(|v| v.as_array()) {
        for row in scheds {
            let id = value_to_trimmed(row.get("id"));
            let doc_id = value_to_trimmed(row.get("document_id"));
            if id.is_empty() || doc_id.is_empty() {
                continue;
            }
            let kind = value_to_trimmed(row.get("kind"));
            let precision = value_to_trimmed(row.get("precision"));
            let prec = if precision.is_empty() {
                "day".to_string()
            } else {
                precision
            };
            sched_map.insert(id, (doc_id, kind, prec));
        }
    }

    let today = Local::now().date_naive();
    let plus30_iso = format_iso(today + ChronoDuration::days(30));

    let mut due_alerts: Vec<DueAlertItem> = Vec::new();
    if let Some(reports) = data.get("LICH_SU").and_then(|v| v.as_array()) {
        for row in reports {
            let completed = value_to_trimmed(row.get("completed_date"));
            if !completed.is_empty() {
                continue;
            }
            let sched_id = value_to_trimmed(row.get("schedule_id"));
            let Some((doc_id, kind, prec)) = sched_map.get(&sched_id) else {
                continue;
            };
            if prec != "day" {
                continue;
            }
            let raw_due = value_to_trimmed(row.get("due_date"));
            let Some(due_iso) = normalize_iso_day(&raw_due) else {
                continue;
            };
            if due_iso.as_str() > plus30_iso.as_str() {
                continue;
            }
            let (doc_code, doc_summary) = doc_map
                .get(doc_id)
                .cloned()
                .unwrap_or_else(|| (doc_id.clone(), kind.clone()));
            due_alerts.push(DueAlertItem {
                id: value_to_trimmed(row.get("id")),
                due_date: due_iso,
                doc_code,
                summary: if doc_summary.is_empty() {
                    kind.clone()
                } else {
                    doc_summary
                },
            });
        }
    }

    due_alerts.sort_by(|a, b| a.due_date.cmp(&b.due_date));
    due_alerts.truncate(60);

    let mut next_state = DesktopBgState {
        overdue_count: 0,
        urgent_today_count: 0,
        soon_7_count: 0,
        total_alerts_count: 0,
        due_alerts,
        last_backup_at: prev_backup_at,
        updated_at: Some(Local::now().to_rfc3339()),
    };
    recompute_counts_for_today(&mut next_state, today);

    Ok(SheetBgPullOutcome {
        updated: revision > prev_revision && revision > 0,
        revision,
        spreadsheet_name,
        bg_state: next_state,
    })
}

pub fn format_deadline_alert_body(bg_state: &DesktopBgState) -> Option<(String, String)> {
    if bg_state.total_alerts_count == 0 {
        return None;
    }

    let title = if bg_state.overdue_count > 0 {
        format!(
            "QLVB PRO — {} báo cáo quá hạn!",
            bg_state.overdue_count
        )
    } else if bg_state.urgent_today_count > 0 {
        format!(
            "QLVB PRO — {} báo cáo đến hạn HÔM NAY!",
            bg_state.urgent_today_count
        )
    } else {
        "QLVB PRO — Nhắc hạn báo cáo".to_string()
    };

    let mut summary_parts = Vec::new();
    if bg_state.overdue_count > 0 {
        summary_parts.push(format!("{} quá hạn", bg_state.overdue_count));
    }
    if bg_state.urgent_today_count > 0 {
        summary_parts.push(format!("{} đến hạn hôm nay", bg_state.urgent_today_count));
    }
    if bg_state.soon_7_count > bg_state.urgent_today_count {
        summary_parts.push(format!(
            "{} trong 7 ngày tới",
            bg_state.soon_7_count - bg_state.urgent_today_count
        ));
    }

    let mut body = if summary_parts.is_empty() {
        format!(
            "Có {} kỳ báo cáo cần theo dõi trong 30 ngày tới.",
            bg_state.total_alerts_count
        )
    } else {
        format!(
            "Tổng {} kỳ cần xử lý ({}).",
            bg_state.total_alerts_count,
            summary_parts.join(", ")
        )
    };

    if let Some(first) = bg_state.due_alerts.first() {
        let short_sum: String = first.summary.chars().take(64).collect();
        body.push_str(&format!("\n• [{}] {}", first.doc_code, short_sum));
    }

    Some((title, body))
}

#[cfg(target_os = "windows")]
pub mod win_sys_util {
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
        RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_DWORD, REG_SZ,
    };
    use windows_sys::Win32::System::Threading::{
        CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_TIP, NIIF_INFO, NIIF_LARGE_ICON, NIIF_USER,
        NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyIcon, DestroyWindow, DispatchMessageW, GetSystemMetrics, LoadIconW,
        LoadImageW, PeekMessageW, TranslateMessage, HICON, IDI_APPLICATION, IMAGE_ICON,
        LR_DEFAULTCOLOR, LR_LOADFROMFILE, MSG, PM_REMOVE, SM_CXICON, SM_CXSMICON, SM_CYICON,
        SM_CYSMICON, WS_POPUP,
    };

    const NOTIFY_ICON_PNG: &[u8] = include_bytes!("../icons/notify-logo.png");
    const NOTIFY_ICON_ICO: &[u8] = include_bytes!("../icons/notify-logo.ico");

    const INSTANCE_MUTEX_NAME: &str = "Local\\QLVB_PRO_Desktop_App_SingleInstance";
    const WAKE_EVENT_NAME: &str = "Local\\QLVB_PRO_Desktop_App_WakeEvent";
    const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const RUN_VALUE_NAME: &str = "QLVB_PRO_Desktop";
    const WAIT_OBJECT_0_U32: u32 = 0;
    const INFINITE_U32: u32 = 0xFFFF_FFFF;
    const EVENT_MODIFY_STATE_U32: u32 = 0x0002;
    static NOTIFY_UID_SEQ: AtomicU32 = AtomicU32::new(500);

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn copy_wide_fixed(dst: &mut [u16], text: &str) {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let n = utf16.len().min(dst.len().saturating_sub(1));
        dst.fill(0);
        dst[..n].copy_from_slice(&utf16[..n]);
    }

    pub struct SingleInstanceGuard {
        mutex_handle: HANDLE,
        wake_event: HANDLE,
    }

    unsafe impl Send for SingleInstanceGuard {}
    unsafe impl Sync for SingleInstanceGuard {}

    impl SingleInstanceGuard {
        pub fn wake_event_raw(&self) -> isize {
            self.wake_event as isize
        }
    }

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            unsafe {
                if !self.wake_event.is_null() {
                    CloseHandle(self.wake_event);
                }
                if !self.mutex_handle.is_null() {
                    CloseHandle(self.mutex_handle);
                }
            }
        }
    }

    pub fn try_acquire_single_instance() -> Option<SingleInstanceGuard> {
        unsafe {
            let m_name = to_wide(INSTANCE_MUTEX_NAME);
            let m_handle = CreateMutexW(null(), 1, m_name.as_ptr());
            if m_handle.is_null() {
                return Some(SingleInstanceGuard {
                    mutex_handle: null_mut(),
                    wake_event: null_mut(),
                });
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(m_handle);
                // Signal running instance to restore/open the main window
                let e_name = to_wide(WAKE_EVENT_NAME);
                let ev = OpenEventW(EVENT_MODIFY_STATE_U32, 0, e_name.as_ptr());
                if !ev.is_null() {
                    let _ = SetEvent(ev);
                    CloseHandle(ev);
                }
                return None;
            }
            let e_name = to_wide(WAKE_EVENT_NAME);
            let wake_ev = CreateEventW(null(), 0, 0, e_name.as_ptr());
            Some(SingleInstanceGuard {
                mutex_handle: m_handle,
                wake_event: wake_ev,
            })
        }
    }

    pub fn wait_for_wake_event(raw_event: isize) -> bool {
        if raw_event == 0 {
            return false;
        }
        unsafe { WaitForSingleObject(raw_event as HANDLE, INFINITE_U32) == WAIT_OBJECT_0_U32 }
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
        // Always boot quietly in tray (--background) to save RAM at Windows login
        let command = format!("\"{}\" --background", exe_path.display());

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
                    "Không mở được Windows Registry Run (mã lỗi {})",
                    open_status
                ));
            }

            let result = if enable {
                let wide_val = to_wide(&command);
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

    fn ensure_app_icon_files() -> (Option<std::path::PathBuf>, Option<std::path::PathBuf>) {
        let dir = super::resolve_data_dir();
        let _ = std::fs::create_dir_all(&dir);
        let png_path = dir.join("notify-logo.png");
        let ico_path = dir.join("notify-logo.ico");
        let write_if_changed = |path: &std::path::Path, bytes: &[u8]| -> Option<std::path::PathBuf> {
            let needs_write = match std::fs::read(path) {
                Ok(existing) => existing != bytes,
                Err(_) => true,
            };
            if needs_write {
                if std::fs::write(path, bytes).is_err() {
                    return None;
                }
            }
            Some(path.to_path_buf())
        };
        (
            write_if_changed(&png_path, NOTIFY_ICON_PNG),
            write_if_changed(&ico_path, NOTIFY_ICON_ICO),
        )
    }

    unsafe fn load_app_icon(
        hinst: windows_sys::Win32::Foundation::HMODULE,
        ico_path: Option<&std::path::Path>,
        cx: i32,
        cy: i32,
    ) -> Option<HICON> {
        if let Some(p) = ico_path {
            let wide = to_wide(&p.to_string_lossy());
            let h = LoadImageW(
                null_mut(),
                wide.as_ptr(),
                IMAGE_ICON,
                cx,
                cy,
                LR_LOADFROMFILE | LR_DEFAULTCOLOR,
            );
            if !h.is_null() {
                return Some(h as HICON);
            }
        }
        for res_id in [1usize, 32512usize] {
            let h = LoadImageW(
                hinst,
                res_id as *const u16,
                IMAGE_ICON,
                cx,
                cy,
                LR_DEFAULTCOLOR,
            );
            if !h.is_null() {
                return Some(h as HICON);
            }
        }
        None
    }

    /// Register HKCU AppUserModelId so portable Windows 10/11 EXEs show up cleanly
    /// with their full-color icon in System Notification settings & toast banners
    /// without requiring an installer or admin privileges.
    pub fn ensure_windows_aumid(app_id: &str, display_name: &str) {
        let (png_path, _ico_path) = ensure_app_icon_files();
        let subkey_str = format!("Software\\Classes\\AppUserModelId\\{}", app_id);
        unsafe {
            let subkey = to_wide(&subkey_str);
            let mut hkey: HKEY = null_mut();
            let status = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                null(),
                0,
                KEY_SET_VALUE,
                null(),
                &mut hkey,
                null_mut(),
            );
            if status != 0 || hkey.is_null() {
                return;
            }
            let name_k = to_wide("DisplayName");
            let name_v = to_wide(display_name);
            let _ = RegSetValueExW(
                hkey,
                name_k.as_ptr(),
                0,
                REG_SZ,
                name_v.as_ptr() as *const u8,
                (name_v.len() * std::mem::size_of::<u16>()) as u32,
            );
            let show_k = to_wide("ShowInSettings");
            let show_v: u32 = 1;
            let _ = RegSetValueExW(
                hkey,
                show_k.as_ptr(),
                0,
                REG_DWORD,
                &show_v as *const u32 as *const u8,
                std::mem::size_of::<u32>() as u32,
            );
            let bg_k = to_wide("IconBackgroundColor");
            let bg_v = to_wide("00000000");
            let _ = RegSetValueExW(
                hkey,
                bg_k.as_ptr(),
                0,
                REG_SZ,
                bg_v.as_ptr() as *const u8,
                (bg_v.len() * std::mem::size_of::<u16>()) as u32,
            );
            if let Some(p) = png_path {
                let icon_k = to_wide("IconUri");
                let icon_v = to_wide(&p.to_string_lossy());
                let _ = RegSetValueExW(
                    hkey,
                    icon_k.as_ptr(),
                    0,
                    REG_SZ,
                    icon_v.as_ptr() as *const u8,
                    (icon_v.len() * std::mem::size_of::<u16>()) as u32,
                );
            }
            RegCloseKey(hkey);
        }
    }

    /// Display a native Windows tray balloon/toast using Shell_NotifyIconW (NIF_INFO).
    /// Windows 10/11 renders this directly as a Toast notification banner + Action Center
    /// item even for portable unsigned EXEs with no installer shortcut.
    pub fn show_native_tray_balloon(title: &str, body: &str) -> Result<(), String> {
        let title_owned = title.to_string();
        let body_owned = body.to_string();
        let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();

        std::thread::spawn(move || unsafe {
            let hinst = GetModuleHandleW(null());
            let cls = to_wide("STATIC");
            let wname = to_wide("QLVB_PRO_NotifyHost");
            let hwnd = CreateWindowExW(
                0,
                cls.as_ptr(),
                wname.as_ptr(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                hinst,
                null(),
            );
            if hwnd.is_null() {
                let _ = tx.send(Err("Không tạo được cửa sổ thông báo Win32.".to_string()));
                return;
            }

            let (_png_path, ico_path) = ensure_app_icon_files();
            let sm_cx = GetSystemMetrics(SM_CXSMICON).max(16);
            let sm_cy = GetSystemMetrics(SM_CYSMICON).max(16);
            let lg_cx = GetSystemMetrics(SM_CXICON).max(32);
            let lg_cy = GetSystemMetrics(SM_CYICON).max(32);

            let owned_small = load_app_icon(hinst, ico_path.as_deref(), sm_cx, sm_cy);
            let owned_large = load_app_icon(hinst, ico_path.as_deref(), 256, 256)
                .or_else(|| load_app_icon(hinst, ico_path.as_deref(), lg_cx, lg_cy));
            let fallback_icon = LoadIconW(null_mut(), IDI_APPLICATION);

            let uid = NOTIFY_UID_SEQ.fetch_add(1, Ordering::Relaxed);
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = hwnd;
            nid.uID = uid;
            nid.uFlags = NIF_ICON | NIF_TIP | NIF_INFO;
            nid.hIcon = owned_small.or(owned_large).unwrap_or(fallback_icon);
            if let Some(balloon_icon) = owned_large {
                nid.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON;
                nid.hBalloonIcon = balloon_icon;
            } else {
                nid.dwInfoFlags = NIIF_INFO;
            }
            copy_wide_fixed(&mut nid.szTip, "QLVB PRO Desktop");
            copy_wide_fixed(&mut nid.szInfoTitle, &title_owned);
            copy_wide_fixed(&mut nid.szInfo, &body_owned);

            let ok = Shell_NotifyIconW(NIM_ADD, &nid) != 0;
            if !ok {
                if let Some(h) = owned_small {
                    DestroyIcon(h);
                }
                if let Some(h) = owned_large {
                    DestroyIcon(h);
                }
                DestroyWindow(hwnd);
                let _ = tx.send(Err(
                    "Windows từ chối Shell_NotifyIconW (kiểm tra khay hệ thống / quyền thông báo)."
                        .to_string(),
                ));
                return;
            }

            let _ = tx.send(Ok(()));

            // Keep temporary notify handle alive briefly so Action Center finishes displaying the banner
            let start = Instant::now();
            let mut msg: MSG = std::mem::zeroed();
            while start.elapsed() < Duration::from_secs(8) {
                while PeekMessageW(&mut msg, hwnd, 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                std::thread::sleep(Duration::from_millis(80));
            }

            let mut del: NOTIFYICONDATAW = std::mem::zeroed();
            del.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            del.hWnd = hwnd;
            del.uID = uid;
            let _ = Shell_NotifyIconW(NIM_DELETE, &del);
            if let Some(h) = owned_small {
                DestroyIcon(h);
            }
            if let Some(h) = owned_large {
                DestroyIcon(h);
            }
            DestroyWindow(hwnd);
        });

        rx.recv_timeout(Duration::from_secs(3))
            .unwrap_or_else(|_| Err("Quá thời gian gửi thông báo Windows.".to_string()))
    }
}

#[cfg(not(target_os = "windows"))]
pub mod win_sys_util {
    pub struct SingleInstanceGuard;
    impl SingleInstanceGuard {
        pub fn wake_event_raw(&self) -> isize {
            0
        }
    }
    pub fn try_acquire_single_instance() -> Option<SingleInstanceGuard> {
        Some(SingleInstanceGuard)
    }
    pub fn wait_for_wake_event(_raw_event: isize) -> bool {
        false
    }
    pub fn is_autostart_enabled() -> bool {
        false
    }
    pub fn set_autostart_enabled(_enable: bool) -> Result<(), String> {
        Ok(())
    }
    pub fn ensure_windows_aumid(_app_id: &str, _display_name: &str) {}
    pub fn show_native_tray_balloon(_title: &str, _body: &str) -> Result<(), String> {
        Err("Chỉ hỗ trợ trên Windows.".to_string())
    }
}
