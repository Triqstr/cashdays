use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct CivilDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl CivilDate {
    pub fn new(year: i32, month: u32, day: u32) -> Result<Self, String> {
        if !(1..=12).contains(&month) {
            return Err(format!("Invalid month: {month}"));
        }
        let max_d = days_in_month(year, month);
        if day == 0 || day > max_d {
            return Err(format!("Invalid day {day} for {year}-{month:02}"));
        }
        Ok(Self { year, month, day })
    }

    /// Clamps a target day (such as 31) to the last valid day of (year, month).
    pub fn clamped(year: i32, month: u32, desired_day: u32) -> Self {
        let max_d = days_in_month(year, month);
        let d = desired_day.clamp(1, max_d);
        Self {
            year,
            month,
            day: d,
        }
    }

    pub fn parse_ymd(s: &str) -> Result<Self, String> {
        let parts: Vec<&str> = s.trim().split('-').collect();
        if parts.len() != 3 {
            return Err(format!("Expected YYYY-MM-DD date, got '{s}'"));
        }
        let y: i32 = parts[0].parse().map_err(|_| format!("Bad year in '{s}'"))?;
        let m: u32 = parts[1].parse().map_err(|_| format!("Bad month in '{s}'"))?;
        let d: u32 = parts[2].parse().map_err(|_| format!("Bad day in '{s}'"))?;
        Self::new(y, m, d)
    }

    pub fn to_days(self) -> i64 {
        days_from_civil(self.year, self.month, self.day)
    }

    pub fn from_days(days: i64) -> Self {
        let (year, month, day) = civil_from_days(days);
        Self { year, month, day }
    }

    pub fn add_days(self, delta: i64) -> Self {
        Self::from_days(self.to_days() + delta)
    }

    /// Returns 0 = Mon .. 6 = Sun.
    pub fn weekday_mon0(self) -> u32 {
        ((self.to_days() + 3).rem_euclid(7)) as u32
    }

    /// Returns 0 = Sun .. 6 = Sat.
    pub fn weekday_sun0(self) -> u32 {
        ((self.to_days() + 4).rem_euclid(7)) as u32
    }

    pub fn fmt_ymd(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

pub fn month_name(month: u32) -> &'static str {
    match month {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        12 => "December",
        _ => "Unknown",
    }
}

/// Today's date in the local time zone, read straight from the C library (cheap enough to
/// call on every frame, so a long-running tray app notices when midnight passes).
#[cfg(unix)]
fn local_today_from_libc() -> Option<CivilDate> {
    // SAFETY: `time` and `localtime_r` are plain libc calls; `tm` is a zeroed output struct.
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return None;
        }
        CivilDate::new(tm.tm_year + 1900, (tm.tm_mon + 1) as u32, tm.tm_mday as u32).ok()
    }
}

/// The local time as (hour 0-23, minute), or None if the system can't tell.
pub fn local_time_hm() -> Option<(u32, u32)> {
    #[cfg(unix)]
    // SAFETY: same plain libc calls as `local_today_from_libc`.
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return None;
        }
        Some((tm.tm_hour as u32, tm.tm_min as u32))
    }
    #[cfg(not(unix))]
    None
}

/// "2026-12-17 14:50" in local time, from seconds since 1970.
pub fn local_stamp(seconds: i64) -> Option<String> {
    #[cfg(unix)]
    // SAFETY: same plain libc calls as `local_today_from_libc`.
    unsafe {
        let then = seconds as libc::time_t;
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&then, &mut tm).is_null() {
            return None;
        }
        Some(format!(
            "{:04}-{:02}-{:02} {:02}:{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min
        ))
    }
    #[cfg(not(unix))]
    {
        let _ = seconds;
        None
    }
}

/// Three-letter day name: "Sun", "Mon", ... "Sat".
pub fn weekday_abbr(date: CivilDate) -> &'static str {
    ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][date.weekday_sun0() as usize]
}

pub fn local_today_date() -> CivilDate {
    #[cfg(unix)]
    if let Some(d) = local_today_from_libc() {
        return d;
    }
    if let Ok(out) = Command::new("date").arg("+%Y-%m-%d").output() {
        if out.status.success() {
            if let Ok(s) = String::from_utf8(out.stdout) {
                if let Ok(d) = CivilDate::parse_ymd(&s) {
                    return d;
                }
            }
        }
    }
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    CivilDate::from_days(secs.div_euclid(86_400))
}

/// Prints a perpetual Gregorian calendar month (Sun..Sat) with optional markers.
pub fn print_perpetual_month(
    year: i32,
    month: u32,
    today: CivilDate,
    event_days: &[u32],
) -> Result<(), String> {
    if !(1..=12).contains(&month) {
        return Err(format!("Month must be 1..=12, got {month}"));
    }
    println!("\n=== {} {} ===", month_name(month), year);
    println!("Su  Mo  Tu  We  Th  Fr  Sa");

    let first = CivilDate::new(year, month, 1)?;
    let leading_blanks = first.weekday_sun0();
    let total_days = days_in_month(year, month);

    for _ in 0..leading_blanks {
        print!("    ");
    }

    for d in 1..=total_days {
        let is_today = today.year == year && today.month == month && today.day == d;
        let has_event = event_days.contains(&d);
        let cell = if is_today {
            format!("[{d:2}]")
        } else if has_event {
            format!("{d:2}*")
        } else {
            format!("{d:2} ")
        };
        print!("{cell} ");
        let cur = CivilDate::new(year, month, d)?;
        if cur.weekday_sun0() == 6 {
            println!();
        }
    }
    println!("\nLegend: [DD] = Today | DD* = Scheduled cash item\n");
    Ok(())
}

fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y_adj = if m <= 2 { y as i64 - 1 } else { y as i64 };
    let era = if y_adj >= 0 {
        y_adj
    } else {
        y_adj - 399
    } / 400;
    let yoe = (y_adj - era * 400) as u64;
    let m64 = m as u64;
    let d64 = d as u64;
    let doy = (153 * (if m64 > 2 { m64 - 3 } else { m64 + 9 }) + 2) / 5 + d64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z_shifted = z + 719_468;
    let era = if z_shifted >= 0 {
        z_shifted
    } else {
        z_shifted - 146_096
    } / 146_097;
    let doe = (z_shifted - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y_final = if m <= 2 { y + 1 } else { y };
    (y_final as i32, m as u32, d as u32)
}
