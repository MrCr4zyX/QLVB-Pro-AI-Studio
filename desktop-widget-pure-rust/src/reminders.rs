use crate::lunar::{solar_to_lunar, LunarDate};
use crate::model::{days_in_month, format_iso, today_local_date};
use crate::sync::resolve_data_dir;
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReminderCalType {
    Solar,
    Lunar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReminderRepeat {
    None,
    Monthly,
    Yearly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderItem {
    pub id: String,
    pub title: String,
    pub cal_type: ReminderCalType,
    pub day: u32,
    pub month: u32,
    pub year: Option<i32>,
    pub time_hhmm: Option<String>,
    pub repeat: ReminderRepeat,
    pub remind_before_min: u32, // 0 | 15 | 30 | 60
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub completed_dates: Vec<String>, // solar ISO dates ("YYYY-MM-DD") marked done
    #[serde(default)]
    pub last_notified_key: Option<String>,
}

impl ReminderItem {
    pub fn is_done_on(&self, iso: &str) -> bool {
        if self.repeat == ReminderRepeat::None {
            !self.completed_dates.is_empty()
        } else {
            self.completed_dates.iter().any(|d| d == iso)
        }
    }

    pub fn toggle_done_on(&mut self, iso: &str) {
        if self.is_done_on(iso) {
            if self.repeat == ReminderRepeat::None {
                self.completed_dates.clear();
            } else {
                self.completed_dates.retain(|d| d != iso);
            }
        } else {
            if self.repeat == ReminderRepeat::None {
                self.completed_dates.clear();
            }
            if !self.completed_dates.iter().any(|d| d == iso) {
                self.completed_dates.push(iso.to_string());
                if self.completed_dates.len() > 240 {
                    let excess = self.completed_dates.len() - 240;
                    self.completed_dates.drain(0..excess);
                }
            }
        }
    }

    pub fn short_date_label(&self) -> String {
        let suffix = if self.cal_type == ReminderCalType::Lunar {
            " ÂL"
        } else {
            ""
        };
        match self.repeat {
            ReminderRepeat::Monthly => format!("Ngày {:02}{}", self.day, suffix),
            ReminderRepeat::Yearly => format!("{:02}/{:02}{}", self.day, self.month, suffix),
            ReminderRepeat::None => {
                if let Some(y) = self.year {
                    format!("{:02}/{:02}/{}{}", self.day, self.month, y, suffix)
                } else {
                    format!("{:02}/{:02}{}", self.day, self.month, suffix)
                }
            }
        }
    }

    pub fn repeat_label(&self) -> &'static str {
        match self.repeat {
            ReminderRepeat::None => "1 lần",
            ReminderRepeat::Monthly => "Hằng tháng",
            ReminderRepeat::Yearly => "Hằng năm",
        }
    }
}

pub fn generate_reminder_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("rem_{:x}", nanos)
}

pub fn reminders_path() -> PathBuf {
    resolve_data_dir().join("reminders.json")
}

pub fn load_reminders() -> Vec<ReminderItem> {
    let path = reminders_path();
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<ReminderItem>>(&raw).unwrap_or_default()
}

pub fn save_reminders(items: &[ReminderItem]) -> Result<(), String> {
    let dir = resolve_data_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Không tạo được thư mục dữ liệu: {}", e))?;
    let path = dir.join("reminders.json");
    let json = serde_json::to_string_pretty(items)
        .map_err(|e| format!("Lỗi mã hóa JSON nhắc việc: {}", e))?;
    fs::write(path, json).map_err(|e| format!("Không lưu được reminders.json: {}", e))
}

fn lunar_matches_day(item_day: u32, lun: LunarDate, date: NaiveDate) -> bool {
    if lun.day == item_day {
        return true;
    }
    // Handle lunar day 30 when a lunar month only has 29 days (e.g. short tháng Chạp)
    if item_day == 30 && lun.day == 29 {
        if let Some(next) = date.succ_opt() {
            let next_lun = solar_to_lunar(next.year(), next.month(), next.day());
            if next_lun.day == 1 {
                return true;
            }
        }
    }
    false
}

pub fn matches_solar_date(item: &ReminderItem, date: NaiveDate) -> bool {
    let y = date.year();
    let m = date.month();
    let d = date.day();

    match item.cal_type {
        ReminderCalType::Solar => match item.repeat {
            ReminderRepeat::None => item.year == Some(y) && item.month == m && item.day == d,
            ReminderRepeat::Monthly => d == item.day.clamp(1, 31).min(days_in_month(y, m)),
            ReminderRepeat::Yearly => {
                m == item.month && d == item.day.clamp(1, 31).min(days_in_month(y, m))
            }
        },
        ReminderCalType::Lunar => {
            let lun = solar_to_lunar(y, m, d);
            match item.repeat {
                ReminderRepeat::None => {
                    !lun.is_leap
                        && item.year == Some(lun.year)
                        && item.month == lun.month
                        && lunar_matches_day(item.day, lun, date)
                }
                ReminderRepeat::Monthly => lunar_matches_day(item.day, lun, date),
                ReminderRepeat::Yearly => {
                    !lun.is_leap
                        && lun.month == item.month
                        && lunar_matches_day(item.day, lun, date)
                }
            }
        }
    }
}

pub fn matches_iso_date(item: &ReminderItem, iso: &str) -> bool {
    let Ok(d) = NaiveDate::parse_from_str(iso, "%Y-%m-%d") else {
        return false;
    };
    matches_solar_date(item, d)
}

/// Returns indices of reminders occurring on `iso`, sorted by time (timed first) then title.
pub fn reminders_for_iso(items: &[ReminderItem], iso: &str) -> Vec<usize> {
    let Ok(d) = NaiveDate::parse_from_str(iso, "%Y-%m-%d") else {
        return Vec::new();
    };
    let mut idxs: Vec<usize> = items
        .iter()
        .enumerate()
        .filter(|(_, it)| matches_solar_date(it, d))
        .map(|(i, _)| i)
        .collect();
    idxs.sort_by(|&a, &b| {
        let ta = items[a].time_hhmm.as_deref().unwrap_or("99:99");
        let tb = items[b].time_hhmm.as_deref().unwrap_or("99:99");
        ta.cmp(tb).then_with(|| items[a].title.cmp(&items[b].title))
    });
    idxs
}

/// Count active (not done) and total reminders on a given solar date.
pub fn count_reminders_on_date(items: &[ReminderItem], iso: &str) -> (usize, usize) {
    let Ok(d) = NaiveDate::parse_from_str(iso, "%Y-%m-%d") else {
        return (0, 0);
    };
    let mut active = 0usize;
    let mut total = 0usize;
    for it in items {
        if matches_solar_date(it, d) {
            total += 1;
            if !it.is_done_on(iso) {
                active += 1;
            }
        }
    }
    (active, total)
}

/// Find the next occurrence date on or after `from_date` (searches up to 400 days ahead).
pub fn next_occurrence_date(item: &ReminderItem, from_date: NaiveDate) -> Option<NaiveDate> {
    if item.repeat == ReminderRepeat::None {
        if let Some(y) = item.year {
            if item.cal_type == ReminderCalType::Solar {
                let d = item.day.clamp(1, 31).min(days_in_month(y, item.month.clamp(1, 12)));
                let target = NaiveDate::from_ymd_opt(y, item.month.clamp(1, 12), d)?;
                return if target >= from_date {
                    Some(target)
                } else {
                    None
                };
            }
        }
    }
    for offset in 0..=400 {
        let candidate = from_date + Duration::days(offset);
        if matches_solar_date(item, candidate) {
            return Some(candidate);
        }
    }
    None
}

/// Format an ISO solar date ("YYYY-MM-DD") to "dd/mm/yyyy" (or lunar "dd/mm/yyyy" when `cal == Lunar`).
pub fn format_date_input_from_iso(iso: &str, cal: ReminderCalType) -> String {
    let Ok(d) = NaiveDate::parse_from_str(iso, "%Y-%m-%d") else {
        let t = today_local_date();
        return format!("{:02}/{:02}/{:04}", t.day(), t.month(), t.year());
    };
    match cal {
        ReminderCalType::Solar => format!("{:02}/{:02}/{:04}", d.day(), d.month(), d.year()),
        ReminderCalType::Lunar => {
            let l = solar_to_lunar(d.year(), d.month(), d.day());
            format!("{:02}/{:02}/{:04}", l.day, l.month, l.year)
        }
    }
}

/// Parse quick Vietnamese date entry: "dd/mm/yyyy", "dd-mm-yyyy", "yyyy-mm-dd", "dd/mm", or "dd" (monthly).
pub fn parse_date_input(
    raw: &str,
    cal: ReminderCalType,
    repeat: ReminderRepeat,
) -> Result<(u32, u32, Option<i32>), String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("Chưa nhập ngày nhắc.".to_string());
    }
    let today = today_local_date();
    let default_y = match cal {
        ReminderCalType::Solar => today.year(),
        ReminderCalType::Lunar => solar_to_lunar(today.year(), today.month(), today.day()).year,
    };
    let default_m = match cal {
        ReminderCalType::Solar => today.month(),
        ReminderCalType::Lunar => solar_to_lunar(today.year(), today.month(), today.day()).month,
    };

    // Single day number (useful for monthly repeat)
    if s.chars().all(|c| c.is_ascii_digit()) {
        let d = s
            .parse::<u32>()
            .map_err(|_| "Ngày không hợp lệ.".to_string())?;
        let max_d = if cal == ReminderCalType::Lunar { 30 } else { 31 };
        if !(1..=max_d).contains(&d) {
            return Err(format!("Ngày phải từ 1 đến {}.", max_d));
        }
        return Ok((
            d,
            default_m,
            if repeat == ReminderRepeat::None {
                Some(default_y)
            } else {
                None
            },
        ));
    }

    // ISO yyyy-mm-dd
    if let Ok(dt) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return Ok((
            dt.day(),
            dt.month(),
            if repeat == ReminderRepeat::None {
                Some(dt.year())
            } else {
                None
            },
        ));
    }

    let parts: Vec<&str> = s.split(&['/', '-', '.'][..]).filter(|p| !p.is_empty()).collect();
    if parts.len() == 2 {
        let d = parts[0]
            .parse::<u32>()
            .map_err(|_| "Ngày phải là số (vd: 15/02 hoặc 15/02/2027).".to_string())?;
        let m = parts[1]
            .parse::<u32>()
            .map_err(|_| "Tháng phải là số (1–12).".to_string())?;
        validate_dmy(d, m, None, cal)?;
        let y = if repeat == ReminderRepeat::None {
            Some(default_y)
        } else {
            None
        };
        return Ok((d, m, y));
    }
    if parts.len() == 3 {
        let d = parts[0]
            .parse::<u32>()
            .map_err(|_| "Ngày không hợp lệ (vd: 15/02/2027).".to_string())?;
        let m = parts[1]
            .parse::<u32>()
            .map_err(|_| "Tháng không hợp lệ (1–12).".to_string())?;
        let y = parts[2]
            .parse::<i32>()
            .map_err(|_| "Năm không hợp lệ (vd: 2027).".to_string())?;
        if !(1900..=2100).contains(&y) {
            return Err("Năm phải từ 1900 đến 2100.".to_string());
        }
        validate_dmy(d, m, Some(y), cal)?;
        return Ok((
            d,
            m,
            if repeat == ReminderRepeat::None {
                Some(y)
            } else {
                None
            },
        ));
    }

    Err("Định dạng ngày chưa đúng (vd: 20/01/2027 hoặc 15/12).".to_string())
}

fn validate_dmy(d: u32, m: u32, y: Option<i32>, cal: ReminderCalType) -> Result<(), String> {
    if !(1..=12).contains(&m) {
        return Err("Tháng phải từ 1 đến 12.".to_string());
    }
    let max_d = match cal {
        ReminderCalType::Lunar => 30,
        ReminderCalType::Solar => {
            if let Some(yy) = y {
                days_in_month(yy, m)
            } else {
                match m {
                    2 => 29,
                    4 | 6 | 9 | 11 => 30,
                    _ => 31,
                }
            }
        }
    };
    if !(1..=max_d).contains(&d) {
        return Err(format!("Ngày tháng {} chỉ từ 1 đến {}.", m, max_d));
    }
    Ok(())
}

/// Parse optional time string ("HH:MM", "H:MM", "HHhMM"). Empty returns Ok(None).
pub fn parse_time_input(raw: &str) -> Result<Option<String>, String> {
    let s = raw.trim().to_lowercase();
    if s.is_empty() {
        return Ok(None);
    }
    let norm = s.replace('h', ":").replace('.', ":");
    let parts: Vec<&str> = norm.split(':').collect();
    if parts.len() == 2 {
        let hh = parts[0]
            .trim()
            .parse::<u32>()
            .map_err(|_| "Giờ nhắc chưa đúng (vd: 08:30).".to_string())?;
        let mm = parts[1]
            .trim()
            .parse::<u32>()
            .map_err(|_| "Phút nhắc chưa đúng (vd: 08:30).".to_string())?;
        if hh <= 23 && mm <= 59 {
            return Ok(Some(format!("{:02}:{:02}", hh, mm)));
        }
    }
    Err("Giờ nhắc phải theo dạng HH:MM (vd: 08:30) hoặc để trống.".to_string())
}

/// Checks if any active reminder should fire a Windows notification at `now`.
/// Checks today and tomorrow so reminders near midnight with early alert still trigger cleanly.
/// Returns `(title, body)` pairs and updates `last_notified_key` on matched items.
pub fn collect_due_notifications(
    items: &mut [ReminderItem],
    now: DateTime<Local>,
) -> (Vec<(String, String)>, bool) {
    let today = now.date_naive();
    let candidates = [today, today + Duration::days(1)];
    let now_naive = now.naive_local();
    let mut alerts = Vec::new();
    let mut dirty = false;

    for item in items.iter_mut() {
        for &occ_date in &candidates {
            if !matches_solar_date(item, occ_date) {
                continue;
            }
            let iso = format_iso(occ_date);
            if item.is_done_on(&iso) {
                continue;
            }

            let (hh, mm, is_timed) = match item.time_hhmm.as_deref() {
                Some(t) => {
                    let mut sp = t.split(':');
                    let h = sp.next().and_then(|v| v.parse::<u32>().ok()).unwrap_or(8);
                    let m = sp.next().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
                    (h.min(23), m.min(59), true)
                }
                None => (8, 0, false),
            };
            let before_min = if is_timed {
                item.remind_before_min as i64
            } else {
                0
            };
            let Some(occ_time) = NaiveTime::from_hms_opt(hh, mm, 0) else {
                continue;
            };
            let target_dt = occ_date.and_time(occ_time) - Duration::minutes(before_min);
            let window_end = target_dt + Duration::minutes(3);
            if now_naive >= target_dt && now_naive < window_end {
                let key = format!("{}|{:02}:{:02}|{}", iso, hh, mm, before_min);
                if item.last_notified_key.as_deref() == Some(key.as_str()) {
                    continue;
                }
                item.last_notified_key = Some(key);
                dirty = true;

                let title = if is_timed && before_min > 0 {
                    format!("Nhắc việc (còn {} phút)", before_min)
                } else {
                    "Nhắc việc cá nhân".to_string()
                };
                let time_tag = if is_timed {
                    format!("{:02}:{:02} · ", hh, mm)
                } else {
                    String::new()
                };
                let cal_tag = if item.cal_type == ReminderCalType::Lunar {
                    " (ÂL)"
                } else {
                    ""
                };
                let body = if item.note.trim().is_empty() {
                    format!("{}{}{}", time_tag, item.title, cal_tag)
                } else {
                    format!("{}{}{} — {}", time_tag, item.title, cal_tag, item.note.trim())
                };
                alerts.push((title, body));
            }
        }
    }

    (alerts, dirty)
}
