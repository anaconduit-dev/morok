//! UTC-only date helpers. All stored timestamps are UTC; "day" and "month"
//! buckets (`node_user_traffic_daily`, quota resets) are UTC calendar periods.

use chrono::{DateTime, Datelike, NaiveDate, Utc};

/// UTC calendar day containing `ts` (the `node_user_traffic_daily.day` key).
pub fn utc_day(ts: DateTime<Utc>) -> NaiveDate {
    ts.date_naive()
}

/// First day of the UTC month containing `ts`.
pub fn utc_month_start(ts: DateTime<Utc>) -> NaiveDate {
    let d = ts.date_naive();
    NaiveDate::from_ymd_opt(d.year(), d.month(), 1).unwrap_or(d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn day_and_month_buckets_are_utc() {
        let ts = Utc.with_ymd_and_hms(2026, 12, 31, 23, 59, 59).unwrap();
        assert_eq!(utc_day(ts).to_string(), "2026-12-31");
        assert_eq!(utc_month_start(ts).to_string(), "2026-12-01");
    }
}
