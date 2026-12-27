//! Pure Gregorian calendar month model (4/5/6 rows) and Win32 first-day-of-week lookup (B09).
#![allow(unsafe_op_in_unsafe_fn)]
use winrust_common::t;
use windows_sys::Win32::{
    Foundation::SYSTEMTIME,
    Globalization::{GetLocaleInfoW, LOCALE_IFIRSTDAYOFWEEK},
    System::SystemInformation::GetLocalTime,
};

const LOCALE_USER_DEFAULT: u32 = 0x0400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DayCell {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub in_month: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MonthGrid {
    pub year: i32,
    pub month: u8,
    pub monday_first: bool,
    pub rows: Vec<[DayCell; 7]>,
}

pub(crate) fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

pub(crate) fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => if is_leap_year(year) { 29 } else { 28 },
        _ => 30,
    }
}

/// Returns weekday index where `0 = Monday .. 6 = Sunday` (Sakamoto / Howard Hinnant civil algorithm).
pub(crate) fn weekday_mon0(year: i32, month: u8, day: u8) -> u8 {
    let y = year - i32::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = (y - era * 400) as u32;
    let m = month as u32;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day as u32 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days_since_epoch = era as i64 * 146_097 + doe as i64 - 719_468; // 1970-01-01 = Thursday (3)
    (days_since_epoch + 3).rem_euclid(7) as u8
}

pub(crate) fn step_month(year: i32, month: u8, delta: i32) -> (i32, u8) {
    let total = year * 12 + (month.clamp(1, 12) as i32 - 1) + delta;
    (total.div_euclid(12).clamp(1970, 2100), (total.rem_euclid(12) + 1) as u8)
}

/// Builds a 4-, 5-, or 6-row Gregorian month grid honoring `monday_first`.
pub(crate) fn month_grid(year: i32, month: u8, monday_first: bool) -> MonthGrid {
    let month = month.clamp(1, 12);
    let first_mon0 = weekday_mon0(year, month, 1);
    let lead = if monday_first { first_mon0 } else { (first_mon0 + 1) % 7 } as usize;
    let cur_days = days_in_month(year, month) as usize;
    let row_count = (lead + cur_days).div_ceil(7).clamp(4, 6);
    let (py, pm) = step_month(year, month, -1);
    let prev_days = days_in_month(py, pm) as usize;
    let (ny, nm) = step_month(year, month, 1);

    let mut rows = Vec::with_capacity(row_count);
    for r in 0..row_count {
        let mut row = [DayCell { year, month, day: 1, in_month: false }; 7];
        for (c, cell) in row.iter_mut().enumerate() {
            let idx = r * 7 + c;
            if idx < lead {
                *cell = DayCell { year: py, month: pm, day: (prev_days - lead + idx + 1) as u8, in_month: false };
            } else if idx < lead + cur_days {
                *cell = DayCell { year, month, day: (idx - lead + 1) as u8, in_month: true };
            } else {
                *cell = DayCell { year: ny, month: nm, day: (idx - lead - cur_days + 1) as u8, in_month: false };
            }
        }
        rows.push(row);
    }
    MonthGrid { year, month, monday_first, rows }
}

/// Finds the week row containing `(year, month, day)` for the M-sized calendar strip.
pub(crate) fn week_row(grid: &MonthGrid, year: i32, month: u8, day: u8) -> Option<[DayCell; 7]> {
    grid.rows.iter().copied().find(|row| {
        row.iter().any(|c| c.year == year && c.month == month && c.day == day)
    })
}

/// Midnight rollover keeps the month the user explicitly navigated to unchanged (B09).
pub(crate) fn rollover_viewed_month(viewed: (i32, u8), _old_today: (i32, u8, u8), _new_today: (i32, u8, u8)) -> (i32, u8) {
    viewed
}

pub(crate) fn today_ymd() -> (i32, u8, u8) {
    let mut st = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut st) };
    (st.wYear as i32, st.wMonth.clamp(1, 12) as u8, st.wDay.clamp(1, 31) as u8)
}

/// Win32 `LOCALE_IFIRSTDAYOFWEEK`: `"0"` = Monday, `"6"` = Sunday.
pub(crate) fn locale_monday_first() -> bool {
    let mut buf = [0u16; 8];
    let n = unsafe { GetLocaleInfoW(LOCALE_USER_DEFAULT, LOCALE_IFIRSTDAYOFWEEK, buf.as_mut_ptr(), buf.len() as i32) };
    if n > 1 {
        let s = String::from_utf16_lossy(&buf[..(n as usize - 1)]);
        return s.trim() == "0";
    }
    true
}

pub(crate) fn month_name(month: u8) -> &'static str {
    match month {
        1 => t!("Январь", "January", tw: "一月"),
        2 => t!("Февраль", "February", tw: "二月"),
        3 => t!("Март", "March", tw: "三月"),
        4 => t!("Апрель", "April", tw: "四月"),
        5 => t!("Май", "May", tw: "五月"),
        6 => t!("Июнь", "June", tw: "六月"),
        7 => t!("Июль", "July", tw: "七月"),
        8 => t!("Август", "August", tw: "八月"),
        9 => t!("Сентябрь", "September", tw: "九月"),
        10 => t!("Октябрь", "October", tw: "十月"),
        11 => t!("Ноябрь", "November", tw: "十一月"),
        _ => t!("Декабрь", "December", tw: "十二月"),
    }
}

pub(crate) fn weekday_short(idx: usize, monday_first: bool) -> &'static str {
    let mon0 = if monday_first { idx % 7 } else { (idx + 6) % 7 };
    match mon0 {
        0 => t!("Пн", "Mo", tw: "一"),
        1 => t!("Вт", "Tu", tw: "二"),
        2 => t!("Ср", "We", tw: "三"),
        3 => t!("Чт", "Th", tw: "四"),
        4 => t!("Пт", "Fr", tw: "五"),
        5 => t!("Сб", "Sa", tw: "六"),
        _ => t!("Вс", "Su", tw: "日"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn may_2027_has_31_days_and_6_rows_monday_first() {
        let g = month_grid(2027, 5, true);
        assert_eq!(days_in_month(2027, 5), 31);
        assert_eq!(g.rows.len(), 6);
        let in_days: Vec<u8> = g.rows.iter().flatten().filter(|c| c.in_month).map(|c| c.day).collect();
        assert_eq!(in_days.len(), 31);
        assert_eq!(in_days.first(), Some(&1));
        assert_eq!(in_days.last(), Some(&31));
        assert_eq!(g.rows[0][5], DayCell { year: 2027, month: 5, day: 1, in_month: true });
        assert_eq!(g.rows[5][0], DayCell { year: 2027, month: 5, day: 31, in_month: true });
    }

    #[test]
    fn february_2028_leap_has_29_days_and_5_rows() {
        let g = month_grid(2028, 2, true);
        assert!(is_leap_year(2028));
        assert_eq!(days_in_month(2028, 2), 29);
        assert_eq!(g.rows.len(), 5);
        let in_days: Vec<u8> = g.rows.iter().flatten().filter(|c| c.in_month).map(|c| c.day).collect();
        assert_eq!(in_days.len(), 29);
        assert_eq!(in_days.last(), Some(&29));
        assert_eq!(g.rows[0][1], DayCell { year: 2028, month: 2, day: 1, in_month: true });
    }

    #[test]
    fn four_row_month_and_midnight_rollover_preserves_viewed() {
        // February 2026 starts on Sunday: 4 rows Sunday-first, 5 rows Monday-first.
        assert_eq!(month_grid(2026, 2, false).rows.len(), 4);
        assert_eq!(month_grid(2026, 2, true).rows.len(), 5);
        assert_eq!(step_month(2027, 1, -1), (2026, 12));
        assert_eq!(step_month(2027, 12, 1), (2028, 1));
        assert_eq!(rollover_viewed_month((2027, 5), (2026, 12, 31), (2027, 1, 1)), (2027, 5));
        let g = month_grid(2027, 5, true);
        assert!(week_row(&g, 2027, 5, 15).is_some());
    }
}
