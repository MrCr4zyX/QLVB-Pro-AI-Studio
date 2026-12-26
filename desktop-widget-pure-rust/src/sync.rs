use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;
use url::Url;

const QUICK_BUNDLE_PREFIX: &str = "QLVB_SYNC_V1:";

fn default_blur_mode() -> String {
    "wallpaper".to_string()
}

fn default_blur_radius() -> u32 {
    18
}

fn default_tint_pct() -> u8 {
    38
}

fn default_zoom_pct() -> u32 {
    100
}

fn default_show_lunar() -> bool {
    true
}

fn default_day_font_size() -> u8 {
    13
}

fn default_day_font_weight() -> u32 {
    700
}

fn default_auto_collapse_sec() -> u32 {
    45
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetConfig {
    pub web_app_url: String,
    pub secret: String,
    pub theme: String, // "dark" | "light" | "clear"
    #[serde(default = "default_blur_mode")]
    pub blur_mode: String, // "wallpaper" | "dwm_blur" | "acrylic"
    #[serde(default = "default_blur_radius")]
    pub blur_radius: u32, // 0..=36 (TRUE Gaussian blur radius on wallpaper mode)
    #[serde(default = "default_tint_pct")]
    pub tint_pct: u8, // 0..=85 (glass tint density)
    #[serde(default = "default_zoom_pct")]
    pub zoom_pct: u32, // 85..=130 widget scale factor
    #[serde(default = "default_show_lunar")]
    pub show_lunar: bool, // show Vietnamese lunar calendar dates & holidays
    #[serde(default = "default_day_font_size")]
    pub day_font_size: u8, // 10..=18 logical px for calendar day numerals
    #[serde(default = "default_day_font_weight")]
    pub day_font_weight: u32, // 300 | 400 | 500 | 600 | 700
    #[serde(default = "default_auto_collapse_sec")]
    pub auto_collapse_sec: u32, // 0 (off) | 15 | 30 | 45 | 60
    #[serde(default)]
    pub main_app_target: String, // local path (.exe/.html/.lnk) or PWA URL (https://...)
    pub sync_interval_min: u32, // 5 | 10 | 15 | 30
    pub locked: bool,
    pub notify_enabled: bool,
    pub window_x: Option<i32>,
    pub window_y: Option<i32>,
    pub spreadsheet_name: Option<String>,
    pub last_synced_at: Option<String>,
    pub last_revision: u64,
}

impl Default for WidgetConfig {
    fn default() -> Self {
        Self {
            web_app_url: String::new(),
            secret: String::new(),
            theme: "dark".to_string(),
            blur_mode: default_blur_mode(),
            blur_radius: default_blur_radius(),
            tint_pct: default_tint_pct(),
            zoom_pct: default_zoom_pct(),
            show_lunar: default_show_lunar(),
            day_font_size: default_day_font_size(),
            day_font_weight: default_day_font_weight(),
            auto_collapse_sec: default_auto_collapse_sec(),
            main_app_target: String::new(),
            sync_interval_min: 10,
            locked: false,
            notify_enabled: true,
            window_x: None,
            window_y: None,
            spreadsheet_name: None,
            last_synced_at: None,
            last_revision: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CachedSheetData {
    pub spreadsheet_name: Option<String>,
    pub revision: u64,
    pub updated_at: Option<String>,
    pub device_name: Option<String>,
    pub fetched_at: String,
    pub data: Value,
}

#[derive(Debug, Clone)]
pub struct QuickBundleDecoded {
    pub web_app_url: String,
    pub secret: String,
}

#[derive(Debug, Clone)]
pub struct SyncPullResponse {
    pub message: String,
    pub spreadsheet_name: Option<String>,
    pub revision: u64,
    pub fetched_at: String,
    pub data: Option<Value>,
}

/// Separate portable folder so users can run Tauri & Pure Rust widgets side by side safely.
pub fn resolve_data_dir() -> PathBuf {
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            let portable_dir = exe_dir.join("QLVB_PureWidget_Data");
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
        let dir = PathBuf::from(appdata).join("QLVB_PureDesktop_Widget");
        let _ = fs::create_dir_all(&dir);
        return dir;
    }

    let fallback = std::env::temp_dir().join("QLVB_PureDesktop_Widget");
    let _ = fs::create_dir_all(&fallback);
    fallback
}

pub fn load_config() -> WidgetConfig {
    let path = resolve_data_dir().join("qlvb_pure_config.json");
    match fs::read_to_string(path) {
        Ok(raw) => serde_json::from_str::<WidgetConfig>(&raw).unwrap_or_default(),
        Err(_) => WidgetConfig::default(),
    }
}

pub fn save_config(cfg: &WidgetConfig) -> Result<(), String> {
    let path = resolve_data_dir().join("qlvb_pure_config.json");
    let body = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Lỗi tuần tự hóa cấu hình: {}", e))?;
    fs::write(path, body).map_err(|e| format!("Không thể lưu file cấu hình portable: {}", e))
}

pub fn load_cached_data() -> Option<CachedSheetData> {
    let path = resolve_data_dir().join("qlvb_pure_cache.json");
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str::<CachedSheetData>(&raw).ok()
}

pub fn save_cached_data(cache: &CachedSheetData) -> Result<(), String> {
    let path = resolve_data_dir().join("qlvb_pure_cache.json");
    let body = serde_json::to_string(cache)
        .map_err(|e| format!("Lỗi tuần tự hóa dữ liệu cache: {}", e))?;
    fs::write(path, body).map_err(|e| format!("Không thể lưu cache offline: {}", e))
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

pub fn decode_quick_bundle(raw: &str) -> Result<QuickBundleDecoded, String> {
    let clean = raw.trim();
    let Some(b64_part) = clean.strip_prefix(QUICK_BUNDLE_PREFIX) else {
        return Err(
            "Mã cài nhanh phải bắt đầu bằng QLVB_SYNC_V1: (sao chép từ QLVB PRO).".to_string(),
        );
    };
    let compact: String = b64_part.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = BASE64
        .decode(compact.as_bytes())
        .map_err(|_| "Chuỗi mã cài nhanh bị lỗi định dạng Base64.".to_string())?;
    let json_val: Value = serde_json::from_slice(&bytes)
        .map_err(|_| "Không đọc được nội dung JSON trong mã cài nhanh.".to_string())?;

    let web_app_url = json_val
        .get("u")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let secret = json_val
        .get("s")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    if !is_valid_apps_script_url(&web_app_url) || secret.is_empty() {
        return Err("Mã cài nhanh chứa URL Apps Script hoặc Mã bí mật không hợp lệ.".to_string());
    }

    Ok(QuickBundleDecoded {
        web_app_url,
        secret,
    })
}

pub fn pull_from_google_sheet(
    web_app_url: &str,
    secret: &str,
) -> Result<SyncPullResponse, String> {
    let clean_url = web_app_url.trim();
    if !is_valid_apps_script_url(clean_url) {
        return Err(
            "URL Apps Script không hợp lệ (dạng https://script.google.com/macros/s/.../exec)."
                .to_string(),
        );
    }
    let clean_secret = secret.trim();
    if clean_secret.is_empty() {
        return Err("Chưa nhập Mã bí mật (SYNC_SECRET).".to_string());
    }

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| format!("Không khởi tạo được kết nối mạng: {}", e))?;

    let body = serde_json::to_string(&json!({
        "action": "pull",
        "secret": clean_secret
    }))
    .map_err(|e| format!("Lỗi tạo gói tin đồng bộ: {}", e))?;

    let resp = client
        .post(clean_url)
        .header("Content-Type", "text/plain;charset=utf-8")
        .body(body)
        .send()
        .map_err(|e| {
            if e.is_timeout() {
                "Kết nối Google Sheets quá thời gian chờ.".to_string()
            } else {
                format!("Lỗi kết nối Google Sheets: {}", e)
            }
        })?;

    let status = resp.status();
    let text = resp
        .text()
        .map_err(|e| format!("Lỗi đọc phản hồi Google Sheets: {}", e))?;

    let parsed: Value = serde_json::from_str(&text).map_err(|_| {
        if text.contains("accounts.google.com") || text.contains("Sign in") {
            "Apps Script đang yêu cầu đăng nhập Google (hãy chọn quyền Bất kỳ ai / Anyone)."
                .to_string()
        } else {
            format!("Phản hồi Apps Script không phải JSON (HTTP {}).", status.as_u16())
        }
    })?;

    if !status.is_success() {
        let err_msg = parsed
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("Lỗi máy chủ Apps Script");
        return Err(format!("{} (HTTP {})", err_msg, status.as_u16()));
    }

    let ok = parsed.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
    if !ok {
        let msg = parsed
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("Không thể tải dữ liệu từ Google Sheets.")
            .to_string();
        return Err(msg);
    }

    let spreadsheet_name = parsed
        .get("spreadsheetName")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let revision = parsed
        .get("revision")
        .and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok()))
        })
        .unwrap_or(0);
    let updated_at = parsed
        .get("updatedAt")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let device_name = parsed
        .get("deviceName")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let data = parsed.get("data").cloned();
    let fetched_at = chrono::Local::now().to_rfc3339();

    if let Some(ref payload_data) = data {
        let cache = CachedSheetData {
            spreadsheet_name: spreadsheet_name.clone(),
            revision,
            updated_at,
            device_name,
            fetched_at: fetched_at.clone(),
            data: payload_data.clone(),
        };
        let _ = save_cached_data(&cache);
    }

    Ok(SyncPullResponse {
        message: format!(
            "Đồng bộ thành công từ \"{}\" (#{})",
            spreadsheet_name
                .as_deref()
                .unwrap_or("QLVB_PRO_AutoBackup"),
            revision
        ),
        spreadsheet_name,
        revision,
        fetched_at,
        data,
    })
}
