use crate::lunar::{format_lunar_short, holiday_name, is_weekend_or_holiday, solar_to_lunar};
use chrono::{DateTime, Datelike, Local, NaiveDate};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportTag {
    Overdue,
    Urgent,
    Orange,
    Yellow,
    Normal,
    Done,
}

#[derive(Debug, Clone)]
pub struct DocumentInfo {
    pub issued: String,
    pub number: String,
    pub symbol: String,
    pub agency: String,
    pub summary: String,
    pub notes: String,
    pub security_level: String,
    pub effect_status: String,
    pub type_name: String,
    pub fields: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct EnrichedReport {
    pub id: String,
    pub due_date: String,
    pub completed_date: Option<String>,
    pub notes: String,
    pub result_symbol: String,
    pub result_notes: String,
    pub kind: String,
    pub repeat_rule: String,
    pub precision: String, // "day" | "month" | "year"
    pub doc_code: String,
    pub doc: DocumentInfo,
    pub display_due: String,
    pub count_label: String,
    pub tag: ReportTag,
}

#[derive(Debug, Clone)]
pub struct CalendarCell {
    pub date_iso: String,
    pub day_num: u32,
    pub is_current_month: bool,
    pub is_today: bool,
    pub lunar_label: String,
    pub is_lunar_special: bool, // mùng 1 or ngày rằm (15)
    pub is_rest_day: bool,      // Saturday, Sunday, or VN public holiday
    pub is_holiday: bool,
    pub status: Option<ReportTag>,
    pub report_count: usize,
}

pub fn today_local_date() -> NaiveDate {
    Local::now().date_naive()
}

pub fn today_iso() -> String {
    format_iso(today_local_date())
}

pub fn format_iso(d: NaiveDate) -> String {
    format!("{:04}-{:02}-{:02}", d.year(), d.month(), d.day())
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    let (ny, nm) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let next_first = NaiveDate::from_ymd_opt(ny, nm, 1).unwrap_or_else(today_local_date);
    next_first
        .pred_opt()
        .map(|d| d.day())
        .unwrap_or(30)
}

fn value_to_trimmed_string(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

pub fn normalize_date_value(raw: &str) -> String {
    let s = raw.trim();
    if s.is_empty() {
        return String::new();
    }
    let bytes = s.as_bytes();
    if s.len() == 4 && bytes.iter().all(|b| b.is_ascii_digit()) {
        return s.to_string();
    }
    if s.len() == 7
        && bytes[4] == b'-'
        && bytes[..4].iter().all(|b| b.is_ascii_digit())
        && bytes[5..].iter().all(|b| b.is_ascii_digit())
    {
        return s.to_string();
    }
    if s.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[..4].iter().all(|b| b.is_ascii_digit())
        && bytes[5..7].iter().all(|b| b.is_ascii_digit())
        && bytes[8..10].iter().all(|b| b.is_ascii_digit())
    {
        return s.to_string();
    }
    if s.contains('T') {
        if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
            return format_iso(dt.with_timezone(&Local).date_naive());
        }
        if s.len() >= 10 {
            return s[..10].to_string();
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
                return format!("{:04}-{:02}-{:02}", y, m, d);
            }
        }
    }
    s.to_string()
}

pub fn display_date(iso: &str) -> String {
    let clean = normalize_date_value(iso);
    if clean.is_empty() {
        return "—".to_string();
    }
    let parts: Vec<&str> = clean.split('-').collect();
    if parts.len() == 3 {
        return format!("{}/{}/{}", parts[2], parts[1], parts[0]);
    }
    clean
}

fn period_projection(iso: &str) -> String {
    let clean = iso.trim();
    if clean.len() == 4 && clean.chars().all(|c| c.is_ascii_digit()) {
        return format!("{}-12-31", clean);
    }
    if clean.len() == 7 {
        let mut it = clean.split('-');
        if let (Some(y_str), Some(m_str)) = (it.next(), it.next()) {
            if let (Ok(y), Ok(m)) = (y_str.parse::<i32>(), m_str.parse::<u32>()) {
                if (1..=12).contains(&m) {
                    let last = days_in_month(y, m);
                    return format!("{}-{:02}", clean, last);
                }
            }
        }
    }
    clean.to_string()
}

fn parse_iso_date(iso: &str) -> Option<NaiveDate> {
    let clean = iso.trim();
    if clean.len() < 10 {
        return None;
    }
    NaiveDate::parse_from_str(&clean[..10], "%Y-%m-%d").ok()
}

fn add_months(d: NaiveDate, months: i32) -> NaiveDate {
    let total = d.year() * 12 + (d.month() as i32 - 1) + months;
    let y = total.div_euclid(12);
    let m = (total.rem_euclid(12) + 1) as u32;
    let max_d = days_in_month(y, m);
    NaiveDate::from_ymd_opt(y, m, d.day().min(max_d)).unwrap_or(d)
}

fn format_doc_code(number: &str, symbol: &str) -> String {
    let num = number.trim();
    let sym = symbol.trim();
    if sym.is_empty() {
        return if num.is_empty() {
            "Chưa có số hiệu".to_string()
        } else {
            num.to_string()
        };
    }
    if num.is_empty() {
        return sym.to_string();
    }
    let num_low = num.to_lowercase();
    let sym_low = sym.to_lowercase();
    if num_low == sym_low || num_low.ends_with(&format!("/{}", sym_low)) {
        num.to_string()
    } else {
        format!("{}/{}", num, sym)
    }
}

struct ScheduleRow {
    id: String,
    document_id: String,
    kind: String,
    start_date: Option<String>,
    day_of_month: Option<u32>,
    repeat_rule: String,
    precision: String,
}

fn generate_due_dates(s: &ScheduleRow, today: NaiveDate) -> Vec<String> {
    let today_year = today.year();

    if s.kind.starts_with("Định kỳ") {
        let day = s.day_of_month.unwrap_or(15).clamp(1, 31);
        let start_iso = s.start_date.clone().unwrap_or_else(|| format_iso(today));
        let Some(start_date) = parse_iso_date(&period_projection(&start_iso)) else {
            return Vec::new();
        };
        let mut out = Vec::new();

        if s.repeat_rule == "Hằng năm" {
            let start_y = start_date.year();
            let max_y = start_y.max(today_year) + 3;
            let m = start_date.month();
            for y in start_y..=max_y {
                let d = day.min(days_in_month(y, m));
                if let Some(dt) = NaiveDate::from_ymd_opt(y, m, d) {
                    if dt >= start_date {
                        out.push(format_iso(dt));
                    }
                }
            }
        } else {
            let start_idx = start_date.year() * 12 + (start_date.month() as i32 - 1);
            let cur_idx = today_year * 12 + (today.month() as i32 - 1);
            let begin_idx = start_idx.max(cur_idx - 2);
            let end_idx = cur_idx + 14;
            let quarterly = s.repeat_rule == "Hằng quý";
            for idx in begin_idx..=end_idx {
                let y = idx.div_euclid(12);
                let m = (idx.rem_euclid(12) + 1) as u32;
                if quarterly && !matches!(m, 3 | 6 | 9 | 12) {
                    continue;
                }
                let d = day.min(days_in_month(y, m));
                if let Some(dt) = NaiveDate::from_ymd_opt(y, m, d) {
                    if dt >= start_date {
                        out.push(format_iso(dt));
                    }
                }
            }
        }
        return out;
    }

    let Some(ref start_raw) = s.start_date else {
        return Vec::new();
    };
    let proj = period_projection(start_raw);
    let Some(base) = parse_iso_date(&proj) else {
        return Vec::new();
    };

    match s.repeat_rule.as_str() {
        "Không lặp" => vec![proj],
        "Năm sau" => {
            let ny = base.year() + 1;
            let m = base.month();
            let d = base.day().min(days_in_month(ny, m));
            vec![proj, format!("{:04}-{:02}-{:02}", ny, m, d)]
        }
        rule if rule.starts_with("Năm:") => {
            if let Ok(custom_y) = rule[4..].trim().parse::<i32>() {
                if custom_y != base.year() {
                    let m = base.month();
                    let d = base.day().min(days_in_month(custom_y, m));
                    return vec![proj, format!("{:04}-{:02}-{:02}", custom_y, m, d)];
                }
            }
            vec![proj]
        }
        _ => {
            let start_y = base.year();
            let max_y = start_y.max(today_year) + 3;
            let m = base.month();
            let td = base.day();
            (start_y..=max_y)
                .map(|y| {
                    let d = td.min(days_in_month(y, m));
                    format!("{:04}-{:02}-{:02}", y, m, d)
                })
                .collect()
        }
    }
}

fn get_remaining_text(due_iso: &str, completed: Option<&str>, today: NaiveDate) -> (String, ReportTag) {
    if completed.is_some() {
        return ("Hoàn thành".to_string(), ReportTag::Done);
    }
    let Some(due) = parse_iso_date(&period_projection(due_iso)) else {
        return ("Chưa rõ".to_string(), ReportTag::Normal);
    };
    let diff = (due - today).num_days();
    if diff < 0 {
        return (format!("Quá hạn {} ngày", -diff), ReportTag::Overdue);
    }
    if diff == 0 {
        return ("Đến hạn hôm nay".to_string(), ReportTag::Urgent);
    }
    if diff <= 7 {
        return (format!("Còn {} ngày", diff), ReportTag::Urgent);
    }
    if diff <= 15 {
        return (format!("Còn {} ngày", diff), ReportTag::Orange);
    }
    if diff <= 30 {
        return (format!("Còn {} ngày", diff), ReportTag::Yellow);
    }

    let mut months = (due.year() - today.year()) * 12 + (due.month() as i32 - today.month() as i32);
    if months > 0 && add_months(today, months) > due {
        months -= 1;
    }
    let inter = add_months(today, months);
    let days = (due - inter).num_days();
    if months <= 0 {
        (format!("Còn {} ngày", diff), ReportTag::Normal)
    } else {
        (format!("Còn {}t {}n", months, days), ReportTag::Normal)
    }
}

pub fn build_enriched_reports(raw_data: &Value) -> Vec<EnrichedReport> {
    let arr = |key: &str| -> &[Value] {
        raw_data
            .get(key)
            .and_then(|v| v.as_array())
            .map(|a| a.as_slice())
            .unwrap_or(&[])
    };

    let mut type_map: HashMap<i64, String> = HashMap::new();
    for item in arr("LOAI_VAN_BAN") {
        let id = value_to_trimmed_string(item.get("id")).parse::<i64>().ok();
        let name = value_to_trimmed_string(item.get("name"));
        if let Some(i) = id {
            if !name.is_empty() {
                type_map.insert(i, name);
            }
        }
    }

    let mut field_map: HashMap<i64, String> = HashMap::new();
    for item in arr("LINH_VUC") {
        let id = value_to_trimmed_string(item.get("id")).parse::<i64>().ok();
        let name = value_to_trimmed_string(item.get("name"));
        if let Some(i) = id {
            if !name.is_empty() {
                field_map.insert(i, name);
            }
        }
    }

    let mut doc_fields: HashMap<String, Vec<String>> = HashMap::new();
    for df in arr("VAN_BAN_LINH_VUC") {
        let doc_id = value_to_trimmed_string(df.get("document_id"));
        let fid = value_to_trimmed_string(df.get("field_id")).parse::<i64>().ok();
        if let Some(f) = fid.and_then(|id| field_map.get(&id)) {
            if !doc_id.is_empty() {
                let list = doc_fields.entry(doc_id).or_default();
                if !list.contains(f) {
                    list.push(f.clone());
                }
            }
        }
    }

    let mut doc_map: HashMap<String, DocumentInfo> = HashMap::new();
    for d in arr("VAN_BAN") {
        let id = value_to_trimmed_string(d.get("id"));
        if id.is_empty() {
            continue;
        }
        let type_name = value_to_trimmed_string(d.get("type_id"))
            .parse::<i64>()
            .ok()
            .and_then(|tid| type_map.get(&tid).cloned())
            .unwrap_or_default();
        let fields = doc_fields.get(&id).cloned().unwrap_or_default();
        doc_map.insert(
            id,
            DocumentInfo {
                issued: normalize_date_value(&value_to_trimmed_string(d.get("issued"))),
                number: value_to_trimmed_string(d.get("number")),
                symbol: value_to_trimmed_string(d.get("symbol")),
                agency: value_to_trimmed_string(d.get("agency")),
                summary: value_to_trimmed_string(d.get("summary")),
                notes: value_to_trimmed_string(d.get("notes")),
                security_level: {
                    let s = value_to_trimmed_string(d.get("security_level"));
                    if s.is_empty() { "Thường".to_string() } else { s }
                },
                effect_status: {
                    let s = value_to_trimmed_string(d.get("effect_status"));
                    if s.is_empty() { "Cần rà soát".to_string() } else { s }
                },
                type_name,
                fields,
            },
        );
    }

    let mut schedules: Vec<ScheduleRow> = Vec::new();
    let mut sched_map: HashMap<String, usize> = HashMap::new();
    for s in arr("LICH_BAO_CAO") {
        let id = value_to_trimmed_string(s.get("id"));
        let document_id = value_to_trimmed_string(s.get("document_id"));
        if id.is_empty() || document_id.is_empty() {
            continue;
        }
        let kind = {
            let k = value_to_trimmed_string(s.get("kind"));
            if k.is_empty() { "Định kỳ 1".to_string() } else { k }
        };
        let sd = normalize_date_value(&value_to_trimmed_string(s.get("start_date")));
        let dom = value_to_trimmed_string(s.get("day_of_month"))
            .parse::<u32>()
            .ok();
        let repeat_rule = {
            let r = value_to_trimmed_string(s.get("repeat_rule"));
            if r.is_empty() { "Không lặp".to_string() } else { r }
        };
        let prec_raw = value_to_trimmed_string(s.get("precision"));
        let precision = if matches!(prec_raw.as_str(), "day" | "month" | "year") {
            prec_raw
        } else {
            "day".to_string()
        };
        sched_map.insert(id.clone(), schedules.len());
        schedules.push(ScheduleRow {
            id,
            document_id,
            kind,
            start_date: if sd.is_empty() { None } else { Some(sd) },
            day_of_month: dom,
            repeat_rule,
            precision,
        });
    }

    struct RawReport {
        id: String,
        schedule_id: String,
        due_date: String,
        completed_date: Option<String>,
        notes: String,
        result_symbol: String,
        result_notes: String,
    }

    let mut merged: Vec<RawReport> = Vec::new();
    let mut existing_keys: HashSet<String> = HashSet::new();

    for r in arr("LICH_SU") {
        let id = value_to_trimmed_string(r.get("id"));
        let schedule_id = value_to_trimmed_string(r.get("schedule_id"));
        let due_date = normalize_date_value(&value_to_trimmed_string(r.get("due_date")));
        if id.is_empty() || schedule_id.is_empty() || due_date.is_empty() {
            continue;
        }
        let cd = normalize_date_value(&value_to_trimmed_string(r.get("completed_date")));
        existing_keys.insert(format!("{}_{}", schedule_id, due_date));
        merged.push(RawReport {
            id,
            schedule_id,
            due_date,
            completed_date: if cd.is_empty() { None } else { Some(cd) },
            notes: value_to_trimmed_string(r.get("notes")),
            result_symbol: value_to_trimmed_string(r.get("result_symbol")),
            result_notes: value_to_trimmed_string(r.get("result_notes")),
        });
    }

    let today = today_local_date();
    let mut gen_idx: u64 = 1;
    for sched in &schedules {
        for due in generate_due_dates(sched, today) {
            let key = format!("{}_{}", sched.id, due);
            if existing_keys.insert(key) {
                merged.push(RawReport {
                    id: format!("gen-{}-{}", gen_idx, sched.id),
                    schedule_id: sched.id.clone(),
                    due_date: due,
                    completed_date: None,
                    notes: String::new(),
                    result_symbol: String::new(),
                    result_notes: String::new(),
                });
                gen_idx += 1;
            }
        }
    }

    let mut enriched = Vec::new();
    for r in merged {
        let Some(&si) = sched_map.get(&r.schedule_id) else {
            continue;
        };
        let sched = &schedules[si];
        let Some(doc) = doc_map.get(&sched.document_id) else {
            continue;
        };

        let (display_due, count_label, tag) = if sched.precision == "day" {
            let (lbl, t) = get_remaining_text(&r.due_date, r.completed_date.as_deref(), today);
            (display_date(&r.due_date), lbl, t)
        } else {
            let parts: Vec<&str> = r.due_date.split('-').collect();
            let dd = if sched.precision == "year" {
                parts.first().copied().unwrap_or(&r.due_date).to_string()
            } else if parts.len() >= 2 {
                format!("{}/{}", parts[1], parts[0])
            } else {
                r.due_date.clone()
            };
            if r.completed_date.is_some() {
                (dd, "Hoàn thành".to_string(), ReportTag::Done)
            } else {
                (dd, "Dự kiến...".to_string(), ReportTag::Yellow)
            }
        };

        enriched.push(EnrichedReport {
            id: r.id,
            due_date: r.due_date,
            completed_date: r.completed_date,
            notes: r.notes,
            result_symbol: r.result_symbol,
            result_notes: r.result_notes,
            kind: sched.kind.clone(),
            repeat_rule: sched.repeat_rule.clone(),
            precision: sched.precision.clone(),
            doc_code: format_doc_code(&doc.number, &doc.symbol),
            doc: doc.clone(),
            display_due,
            count_label,
            tag,
        });
    }

    enriched.sort_by(|a, b| a.due_date.cmp(&b.due_date));
    enriched
}

pub fn build_month_cells(
    year: i32,
    month: u32,
    reports: &[EnrichedReport],
) -> Vec<CalendarCell> {
    let today_str = today_iso();
    let mut by_date: HashMap<&str, Vec<&EnrichedReport>> = HashMap::new();
    for r in reports {
        if r.precision == "day" {
            by_date.entry(r.due_date.as_str()).or_default().push(r);
        }
    }

    let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap_or_else(today_local_date);
    let monday_offset = first.weekday().num_days_from_monday() as usize;
    let total_days = days_in_month(year, month);

    let (prev_y, prev_m) = if month == 1 { (year - 1, 12) } else { (year, month - 1) };
    let prev_days = days_in_month(prev_y, prev_m);

    let mut raw: Vec<(String, u32, bool)> = Vec::with_capacity(42);
    for i in (0..monday_offset).rev() {
        let d = prev_days - i as u32;
        raw.push((format!("{:04}-{:02}-{:02}", prev_y, prev_m, d), d, false));
    }
    for d in 1..=total_days {
        raw.push((format!("{:04}-{:02}-{:02}", year, month, d), d, true));
    }
    let rem = raw.len() % 7;
    if rem > 0 {
        let (next_y, next_m) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
        for d in 1..=(7 - rem as u32) {
            raw.push((format!("{:04}-{:02}-{:02}", next_y, next_m, d), d, false));
        }
    }

    raw.into_iter()
        .map(|(iso, day_num, is_current_month)| {
            let items = by_date.get(iso.as_str());
            let mut status = None;
            let mut report_count = 0;
            if let Some(list) = items {
                report_count = list.len();
                let has_overdue = list
                    .iter()
                    .any(|r| r.completed_date.is_none() && r.tag == ReportTag::Overdue);
                let has_urgent = list
                    .iter()
                    .any(|r| r.completed_date.is_none() && r.tag == ReportTag::Urgent);
                let has_pending = list.iter().any(|r| r.completed_date.is_none());
                status = if has_overdue {
                    Some(ReportTag::Overdue)
                } else if has_urgent {
                    Some(ReportTag::Urgent)
                } else if has_pending {
                    Some(ReportTag::Yellow)
                } else if !list.is_empty() {
                    Some(ReportTag::Done)
                } else {
                    None
                };
            }
            let (lunar_label, is_lunar_special, is_rest_day, is_holiday) =
                if let Some(d) = parse_iso_date(&iso) {
                    let lun = solar_to_lunar(d.year(), d.month(), d.day());
                    let special = lun.day == 1 || lun.day == 15;
                    let hol = holiday_name(d.year(), d.month(), d.day(), lun).is_some();
                    let rest = is_weekend_or_holiday(d.year(), d.month(), d.day(), lun);
                    (format_lunar_short(lun), special, rest, hol)
                } else {
                    (String::new(), false, false, false)
                };
            CalendarCell {
                is_today: iso == today_str,
                date_iso: iso,
                day_num,
                is_current_month,
                lunar_label,
                is_lunar_special,
                is_rest_day,
                is_holiday,
                status,
                report_count,
            }
        })
        .collect()
}

pub fn count_alerts(reports: &[EnrichedReport], year: i32, month: u32) -> (usize, usize, usize) {
    let prefix = format!("{:04}-{:02}", year, month);
    let mut overdue = 0;
    let mut urgent = 0;
    let mut month_pending = 0;
    for r in reports {
        if r.precision != "day" || r.completed_date.is_some() {
            continue;
        }
        if r.tag == ReportTag::Overdue {
            overdue += 1;
        } else if r.tag == ReportTag::Urgent {
            urgent += 1;
        }
        if r.due_date.starts_with(&prefix) {
            month_pending += 1;
        }
    }
    (overdue, urgent, month_pending)
}
