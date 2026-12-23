//! Calendar period definitions and local-time bucket boundary calculations.

use chrono::{
    DateTime, Datelike, Days, LocalResult, NaiveDate, NaiveDateTime, Offset, TimeDelta, TimeZone,
    Timelike, Utc,
};

use crate::model::CoreError;

/// Which day starts a calendar week for [`Period::Week`] queries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WeekStart {
    /// ISO-style week starting on Monday (default).
    #[default]
    Monday,
    /// US-style week starting on Sunday.
    Sunday,
}

/// Reporting and rollup time granularities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Period {
    /// Current local clock hour (`HH:00:00` to next hour).
    Hour,
    /// Current local calendar day (`00:00:00` to next midnight).
    Day,
    /// Current local calendar week starting on [`WeekStart`].
    Week,
    /// Current local calendar month (`1st` to `1st` of next month).
    Month,
    /// Current local calendar year (`Jan 1` to `Jan 1` of next year).
    Year,
}

impl Period {
    /// Computes the `[start, end)` UTC bounds corresponding to the local-time period
    /// containing `instant_utc` in the given timezone `tz`.
    ///
    /// # Mentoring Note (`Tz: TimeZone` generic parameter)
    /// Taking `tz: &Tz` as a generic parameter instead of hardcoding `chrono::Local` keeps
    /// `screentime-core` free of OS calls and lets unit tests pass fixed IANA timezones
    /// (via `chrono-tz`) to test DST spring-forward, fall-back, and half-hour offsets like
    /// `+05:30` deterministically on any machine.
    pub fn bounds_in_tz<Tz: TimeZone>(
        self,
        tz: &Tz,
        instant_utc: DateTime<Utc>,
        week_start: WeekStart,
    ) -> Result<(DateTime<Utc>, DateTime<Utc>), CoreError> {
        let local = instant_utc.with_timezone(tz);

        match self {
            Period::Hour => {
                // Subtracting the local elapsed minutes/seconds/nanoseconds directly from
                // `instant_utc` avoids `DateTime::with_minute(0)` returning `None` during an
                // ambiguous fall-back DST hour while still honoring half-hour offsets like +05:30.
                let elapsed = TimeDelta::minutes(i64::from(local.minute()))
                    + TimeDelta::seconds(i64::from(local.second()))
                    + TimeDelta::nanoseconds(i64::from(local.nanosecond()));
                let start_utc = instant_utc - elapsed;
                let end_utc = start_utc + TimeDelta::hours(1);
                // Split at an offset change inside this clock hour. A fractional
                // DST jump can truncate either side (e.g. Australia/Lord_Howe).
                let offset = local.offset().fix();
                let same = |at: DateTime<Utc>| at.with_timezone(tz).offset().fix() == offset;
                let transition = |mut lo: i64, mut hi: i64, before: bool| {
                    while hi - lo > 1 {
                        let mid = lo + (hi - lo) / 2;
                        if same(start_utc + TimeDelta::seconds(mid)) == before {
                            lo = mid;
                        } else {
                            hi = mid;
                        }
                    }
                    start_utc + TimeDelta::seconds(hi)
                };
                let start = if same(start_utc) {
                    start_utc
                } else {
                    transition(0, elapsed.num_seconds(), false)
                };
                let end = if same(end_utc - TimeDelta::seconds(1)) {
                    end_utc
                } else {
                    transition(elapsed.num_seconds(), 3599, true)
                };
                Ok((start, end))
            }
            Period::Day => {
                let start_date = local.date_naive();
                let end_date = start_date + Days::new(1);
                resolve_date_range(tz, start_date, end_date)
            }
            Period::Week => {
                let offset_days = match week_start {
                    WeekStart::Monday => local.weekday().num_days_from_monday(),
                    WeekStart::Sunday => local.weekday().num_days_from_sunday(),
                };
                let start_date = local.date_naive() - Days::new(u64::from(offset_days));
                let end_date = start_date + Days::new(7);
                resolve_date_range(tz, start_date, end_date)
            }
            Period::Month => {
                let start_date = NaiveDate::from_ymd_opt(local.year(), local.month(), 1)
                    .ok_or_else(|| CoreError::InvalidLocalTime(local.naive_local().to_string()))?;
                let end_date = if local.month() == 12 {
                    NaiveDate::from_ymd_opt(local.year() + 1, 1, 1)
                } else {
                    NaiveDate::from_ymd_opt(local.year(), local.month() + 1, 1)
                }
                .ok_or_else(|| CoreError::InvalidLocalTime(local.naive_local().to_string()))?;
                resolve_date_range(tz, start_date, end_date)
            }
            Period::Year => {
                let start_date = NaiveDate::from_ymd_opt(local.year(), 1, 1)
                    .ok_or_else(|| CoreError::InvalidLocalTime(local.naive_local().to_string()))?;
                let end_date = NaiveDate::from_ymd_opt(local.year() + 1, 1, 1)
                    .ok_or_else(|| CoreError::InvalidLocalTime(local.naive_local().to_string()))?;
                resolve_date_range(tz, start_date, end_date)
            }
        }
    }
}

fn resolve_date_range<Tz: TimeZone>(
    tz: &Tz,
    start_date: NaiveDate,
    end_date: NaiveDate,
) -> Result<(DateTime<Utc>, DateTime<Utc>), CoreError> {
    let start_naive = start_date
        .and_hms_opt(0, 0, 0)
        .ok_or_else(|| CoreError::InvalidLocalTime(start_date.to_string()))?;
    let end_naive = end_date
        .and_hms_opt(0, 0, 0)
        .ok_or_else(|| CoreError::InvalidLocalTime(end_date.to_string()))?;

    Ok((
        resolve_local_midnight(tz, start_naive)?,
        resolve_local_midnight(tz, end_naive)?,
    ))
}

fn resolve_local_midnight<Tz: TimeZone>(
    tz: &Tz,
    naive: NaiveDateTime,
) -> Result<DateTime<Utc>, CoreError> {
    match tz.from_local_datetime(&naive) {
        LocalResult::Single(dt) => Ok(dt.with_timezone(&Utc)),
        LocalResult::Ambiguous(earliest, _latest) => Ok(earliest.with_timezone(&Utc)),
        LocalResult::None => {
            // In timezones that spring forward right at 00:00 (e.g., America/Sao_Paulo
            // historically), 00:00 does not exist; step forward until the first valid instant.
            for mins in 1..=180 {
                let shifted = naive + TimeDelta::minutes(mins);
                if let Some(dt) = tz.from_local_datetime(&shifted).earliest() {
                    return Ok(dt.with_timezone(&Utc));
                }
            }
            Err(CoreError::InvalidLocalTime(naive.to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::FixedOffset;
    use chrono_tz::America::New_York;
    use chrono_tz::Asia::Kolkata;

    use super::*;

    fn utc(y: i32, m: u32, d: u32, h: u32, min: u32, s: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(y, m, d, h, min, s).unwrap()
    }

    #[test]
    fn half_hour_timezone_ist_bounds() {
        // 2026-12-14 01:15+05:30 == 2026-12-13 19:45 UTC
        let instant = utc(2026, 12, 13, 19, 45, 0);

        let (h_start, h_end) = Period::Hour
            .bounds_in_tz(&Kolkata, instant, WeekStart::Monday)
            .unwrap();
        assert_eq!(h_start, utc(2026, 12, 13, 19, 30, 0)); // 01:00+05:30
        assert_eq!(h_end, utc(2026, 12, 13, 20, 30, 0)); // 02:00+05:30

        let (d_start, d_end) = Period::Day
            .bounds_in_tz(&Kolkata, instant, WeekStart::Monday)
            .unwrap();
        assert_eq!(d_start, utc(2026, 12, 13, 18, 30, 0)); // 2026-12-14 00:00+05:30
        assert_eq!(d_end, utc(2026, 12, 14, 18, 30, 0)); // 2026-12-15 00:00+05:30
    }

    #[test]
    fn dst_spring_forward_and_fall_back_days() {
        // America/New_York 2026-03-08: spring forward at 02:00 EST -> 03:00 EDT (23-hour day)
        let spring_instant = utc(2026, 3, 8, 15, 0, 0);
        let (s_start, s_end) = Period::Day
            .bounds_in_tz(&New_York, spring_instant, WeekStart::Monday)
            .unwrap();
        assert_eq!(s_end - s_start, TimeDelta::hours(23));

        // America/New_York 2026-11-01: fall back at 02:00 EDT -> 01:00 EST (25-hour day)
        let fall_instant = utc(2026, 11, 1, 15, 0, 0);
        let (f_start, f_end) = Period::Day
            .bounds_in_tz(&New_York, fall_instant, WeekStart::Monday)
            .unwrap();
        assert_eq!(f_end - f_start, TimeDelta::hours(25));

        // Verify the two 01:xx hours on 2026-11-01 are distinct 1-hour buckets:
        // First 01:30 EDT = 05:30 UTC; Second 01:30 EST = 06:30 UTC
        let (h1_start, h1_end) = Period::Hour
            .bounds_in_tz(&New_York, utc(2026, 11, 1, 5, 30, 0), WeekStart::Monday)
            .unwrap();
        let (h2_start, h2_end) = Period::Hour
            .bounds_in_tz(&New_York, utc(2026, 11, 1, 6, 30, 0), WeekStart::Monday)
            .unwrap();
        assert_eq!(h1_start, utc(2026, 11, 1, 5, 0, 0));
        assert_eq!(h1_end, utc(2026, 11, 1, 6, 0, 0));
        assert_eq!(h2_start, utc(2026, 11, 1, 6, 0, 0));
        assert_eq!(h2_end, utc(2026, 11, 1, 7, 0, 0));
    }

    #[test]
    fn year_and_month_and_week_across_year_boundary() {
        // 2026-12-31 23:30+05:30 (Thursday) == 2026-12-31 18:00 UTC
        let dec_31 = utc(2026, 12, 31, 18, 0, 0);
        let tz = FixedOffset::east_opt(5 * 3600 + 30 * 60).unwrap();

        let (m_start, m_end) = Period::Month
            .bounds_in_tz(&tz, dec_31, WeekStart::Monday)
            .unwrap();
        assert_eq!(m_start, utc(2026, 11, 30, 18, 30, 0)); // 2026-12-01 00:00+05:30
        assert_eq!(m_end, utc(2026, 12, 31, 18, 30, 0)); // 2027-01-01 00:00+05:30

        let (y_start, y_end) = Period::Year
            .bounds_in_tz(&tz, dec_31, WeekStart::Monday)
            .unwrap();
        assert_eq!(y_start, utc(2025, 12, 31, 18, 30, 0)); // 2026-01-01 00:00+05:30
        assert_eq!(y_end, utc(2026, 12, 31, 18, 30, 0)); // 2027-01-01 00:00+05:30

        // Week containing Thu Dec 31, 2026: Mon Dec 28, 2026 .. Mon Jan 4, 2027
        let (w_mon_start, w_mon_end) = Period::Week
            .bounds_in_tz(&tz, dec_31, WeekStart::Monday)
            .unwrap();
        assert_eq!(w_mon_start, utc(2026, 12, 27, 18, 30, 0)); // 2026-12-28 00:00+05:30
        assert_eq!(w_mon_end, utc(2027, 1, 3, 18, 30, 0)); // 2027-01-04 00:00+05:30

        // Week starting Sunday: Sun Dec 27, 2026 .. Sun Jan 3, 2027
        let (w_sun_start, w_sun_end) = Period::Week
            .bounds_in_tz(&tz, dec_31, WeekStart::Sunday)
            .unwrap();
        assert_eq!(w_sun_start, utc(2026, 12, 26, 18, 30, 0)); // 2026-12-27 00:00+05:30
        assert_eq!(w_sun_end, utc(2027, 1, 2, 18, 30, 0)); // 2027-01-03 00:00+05:30
    }
}
