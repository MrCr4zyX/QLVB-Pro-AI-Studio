use chrono::{Datelike, Duration, NaiveDate, Weekday};

const PI: f64 = std::f64::consts::PI;
const VN_TZ: f64 = 7.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LunarDate {
    pub day: u32,
    pub month: u32,
    pub year: i32,
    pub is_leap: bool,
}

/// Convert Gregorian date (dd/mm/yy) to Julian day number (Ho Ngoc Duc algorithm).
fn jd_from_date(dd: i32, mm: i32, yy: i32) -> i32 {
    let a = (14 - mm) / 12;
    let y = yy + 4800 - a;
    let m = mm + 12 * a - 3;
    let mut jd = dd + (153 * m + 2) / 5 + 365 * y + y / 4 - y / 100 + y / 400 - 32045;
    if jd < 2299161 {
        jd = dd + (153 * m + 2) / 5 + 365 * y + y / 4 - 32083;
    }
    jd
}

/// Compute Julian day number of the k-th new moon since 1900-01-01 (GMT+7).
fn get_new_moon_day(k: i32, tz: f64) -> i32 {
    let kf = k as f64;
    let t = kf / 1236.85;
    let t2 = t * t;
    let t3 = t2 * t;
    let dr = PI / 180.0;

    let mut jd1 = 2415020.75933 + 29.53058868 * kf + 0.0001178 * t2 - 0.000000155 * t3;
    jd1 += 0.00033 * ((166.56 + 132.87 * t - 0.009173 * t2) * dr).sin();

    let m = 359.2242 + 29.10535608 * kf - 0.0000333 * t2 - 0.00000347 * t3;
    let mpr = 306.0253 + 385.81691806 * kf + 0.0107306 * t2 + 0.00001236 * t3;
    let f = 21.2964 + 390.67050646 * kf - 0.0016528 * t2 - 0.00000239 * t3;

    let mut c1 = (0.1734 - 0.000393 * t) * (m * dr).sin() + 0.0021 * (2.0 * dr * m).sin();
    c1 = c1 - 0.4068 * (mpr * dr).sin() + 0.0161 * (dr * 2.0 * mpr).sin();
    c1 -= 0.0004 * (dr * 3.0 * mpr).sin();
    c1 = c1 + 0.0104 * (dr * 2.0 * f).sin() - 0.0051 * (dr * (m + mpr)).sin();
    c1 = c1 - 0.0074 * (dr * (m - mpr)).sin() + 0.0004 * (dr * (2.0 * f + m)).sin();
    c1 = c1 - 0.0004 * (dr * (2.0 * f - m)).sin() - 0.0006 * (dr * (2.0 * f + mpr)).sin();
    c1 = c1 + 0.0010 * (dr * (2.0 * f - mpr)).sin() + 0.0005 * (dr * (2.0 * mpr + m)).sin();

    let deltat = if t < -11.0 {
        0.001 + 0.000839 * t + 0.0002261 * t2 - 0.00000845 * t3 - 0.000000081 * t * t3
    } else {
        -0.000278 + 0.000265 * t + 0.000262 * t2
    };

    let jd_new = jd1 + c1 - deltat;
    (jd_new + 0.5 + tz / 24.0).floor() as i32
}

/// Compute solar longitude sector (0..11) at midnight local time for Julian day `jdn`.
fn get_sun_longitude(jdn: i32, tz: f64) -> i32 {
    let t = (jdn as f64 - 2451545.5 - tz / 24.0) / 36525.0;
    let t2 = t * t;
    let dr = PI / 180.0;
    let m = 357.52910 + 35999.05030 * t - 0.0001559 * t2 - 0.00000048 * t * t2;
    let l0 = 280.46645 + 36000.76983 * t + 0.0003032 * t2;
    let mut dl = (1.914600 - 0.004817 * t - 0.000014 * t2) * (dr * m).sin();
    dl += (0.019993 - 0.000101 * t) * (dr * 2.0 * m).sin() + 0.000290 * (dr * 3.0 * m).sin();
    let mut l = (l0 + dl) * dr;
    l -= PI * 2.0 * (l / (PI * 2.0)).floor();
    (l / PI * 6.0).floor() as i32
}

/// Find the day starting lunar month 11 of year `yy`.
fn get_lunar_month_11(yy: i32, tz: f64) -> i32 {
    let off = jd_from_date(31, 12, yy) - 2415021;
    let k = (off as f64 / 29.530588853).floor() as i32;
    let mut nm = get_new_moon_day(k, tz);
    let sun_long = get_sun_longitude(nm, tz);
    if sun_long >= 9 {
        nm = get_new_moon_day(k - 1, tz);
    }
    nm
}

/// Find index offset of leap month relative to month 11 starting at `a11`.
fn get_leap_month_offset(a11: i32, tz: f64) -> i32 {
    let k = ((a11 as f64 - 2415021.076998695) / 29.530588853 + 0.5).floor() as i32;
    let mut last;
    let mut i = 1;
    let mut arc = get_sun_longitude(get_new_moon_day(k + i, tz), tz);
    loop {
        last = arc;
        i += 1;
        arc = get_sun_longitude(get_new_moon_day(k + i, tz), tz);
        if arc == last || i >= 14 {
            break;
        }
    }
    i - 1
}

/// Convert Gregorian date (year, month, day) to Vietnamese LunarDate (GMT+7).
pub fn solar_to_lunar(yy: i32, mm: u32, dd: u32) -> LunarDate {
    let day_number = jd_from_date(dd as i32, mm as i32, yy);
    let k = ((day_number as f64 - 2415021.076998695) / 29.530588853).floor() as i32;
    let mut month_start = get_new_moon_day(k + 1, VN_TZ);
    if month_start > day_number {
        month_start = get_new_moon_day(k, VN_TZ);
    }

    let mut a11 = get_lunar_month_11(yy, VN_TZ);
    let mut b11 = a11;
    let mut lunar_year: i32;
    if a11 >= month_start {
        lunar_year = yy;
        a11 = get_lunar_month_11(yy - 1, VN_TZ);
    } else {
        lunar_year = yy + 1;
        b11 = get_lunar_month_11(yy + 1, VN_TZ);
    }

    let lunar_day = (day_number - month_start + 1).max(1) as u32;
    let diff = ((month_start - a11) as f64 / 29.0).floor() as i32;
    let mut lunar_leap = false;
    let mut lunar_month = diff + 11;

    if b11 - a11 > 365 {
        let leap_month_diff = get_leap_month_offset(a11, VN_TZ);
        if diff >= leap_month_diff {
            lunar_month = diff + 10;
            if diff == leap_month_diff {
                lunar_leap = true;
            }
        }
    }

    if lunar_month > 12 {
        lunar_month -= 12;
    }
    if lunar_month >= 11 && diff < 4 {
        lunar_year -= 1;
    }

    LunarDate {
        day: lunar_day,
        month: lunar_month as u32,
        year: lunar_year,
        is_leap: lunar_leap,
    }
}

/// Short label shown inside calendar grid cell (e.g. "1/12" on mùng 1, "15" on rằm).
pub fn format_lunar_short(lunar: LunarDate) -> String {
    if lunar.day == 1 {
        if lunar.is_leap {
            format!("1/{}N", lunar.month)
        } else {
            format!("1/{}", lunar.month)
        }
    } else {
        lunar.day.to_string()
    }
}

/// Detect official Vietnamese public holidays (Solar + Lunar).
pub fn holiday_name(yy: i32, mm: u32, dd: u32, lunar: LunarDate) -> Option<&'static str> {
    // Fixed solar holidays
    match (mm, dd) {
        (1, 1) => return Some("Tết Dương lịch"),
        (4, 30) => return Some("Giải phóng miền Nam"),
        (5, 1) => return Some("Quốc tế Lao động"),
        (9, 2) => return Some("Quốc khánh"),
        _ => {}
    }

    // Lunar holidays (non-leap)
    if !lunar.is_leap {
        match (lunar.month, lunar.day) {
            (1, 1) => return Some("Mùng 1 Tết"),
            (1, 2) => return Some("Mùng 2 Tết"),
            (1, 3) => return Some("Mùng 3 Tết"),
            (3, 10) => return Some("Giỗ Tổ Hùng Vương"),
            _ => {}
        }
        // Check Tết Eve (29 or 30 tháng Chạp whose next day is 1/1 Lunar)
        if lunar.month == 12 && (lunar.day == 29 || lunar.day == 30) {
            if let Some(d) = NaiveDate::from_ymd_opt(yy, mm, dd) {
                let tomorrow = d + Duration::days(1);
                let tl = solar_to_lunar(tomorrow.year(), tomorrow.month(), tomorrow.day());
                if tl.month == 1 && tl.day == 1 && !tl.is_leap {
                    return Some("Giao thừa (30 Tết)");
                }
            }
        }
    }

    None
}

/// Parse ISO date "YYYY-MM-DD" and return a Vietnamese warning note if it falls on a weekend or holiday.
pub fn rest_day_note(iso: &str) -> Option<String> {
    let clean = iso.trim();
    if clean.len() < 10 {
        return None;
    }
    let date = NaiveDate::parse_from_str(&clean[..10], "%Y-%m-%d").ok()?;
    let lunar = solar_to_lunar(date.year(), date.month(), date.day());
    let hol = holiday_name(date.year(), date.month(), date.day(), lunar);
    let wk = date.weekday();

    if let Some(h_name) = hol {
        return Some(format!("Ngày lễ: {} (nên nộp sớm)", h_name));
    }
    match wk {
        Weekday::Sat => Some("Rơi vào Thứ 7 (nên nộp trước Thứ 6)".to_string()),
        Weekday::Sun => Some("Rơi vào Chủ nhật (nên nộp trước Thứ 6)".to_string()),
        _ => None,
    }
}

/// Compact badge text for list cards when a deadline falls on a rest day.
pub fn rest_day_short_tag(iso: &str) -> Option<&'static str> {
    let clean = iso.trim();
    if clean.len() < 10 {
        return None;
    }
    let date = NaiveDate::parse_from_str(&clean[..10], "%Y-%m-%d").ok()?;
    let lunar = solar_to_lunar(date.year(), date.month(), date.day());
    if holiday_name(date.year(), date.month(), date.day(), lunar).is_some() {
        return Some("Lễ");
    }
    match date.weekday() {
        Weekday::Sat => Some("T7"),
        Weekday::Sun => Some("CN"),
        _ => None,
    }
}

/// Check whether a date is Saturday, Sunday, or an official Vietnamese holiday.
pub fn is_weekend_or_holiday(yy: i32, mm: u32, dd: u32, lunar: LunarDate) -> bool {
    if holiday_name(yy, mm, dd, lunar).is_some() {
        return true;
    }
    if let Some(d) = NaiveDate::from_ymd_opt(yy, mm, dd) {
        return matches!(d.weekday(), Weekday::Sat | Weekday::Sun);
    }
    false
}
