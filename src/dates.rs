//! Dates as a person would say them.

use std::time::{SystemTime, UNIX_EPOCH};

use gtk::glib::DateTime;

/// In seconds, like every date of a game.
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |now| now.as_secs() as i64)
}

pub fn relative(timestamp: i64) -> String {
    match (DateTime::from_unix_local(timestamp), DateTime::now_local()) {
        (Ok(then), Ok(now)) => describe(&then, &now),
        _ => String::new(),
    }
}

/// By calendar days, not by periods of 24 hours: late last night is "Yesterday".
pub fn describe(then: &DateTime, now: &DateTime) -> String {
    let days = day_number(now) - day_number(then);
    let weekday = i64::from(now.day_of_week()); // Monday is 1
    let months = (now.year() - then.year()) * 12 + now.month() - then.month();
    let format = |pattern| then.format(pattern).map(String::from).unwrap_or_default();
    match days {
        ..=0 => "Today".into(),
        1 => "Yesterday".into(),
        _ if days < weekday => format("%A"),
        _ if days < weekday + 7 => "Last Week".into(),
        _ if months == 0 => "This Month".into(),
        _ if months == 1 => "Last Month".into(),
        _ if now.year() == then.year() => format("%B"),
        _ if now.year() == then.year() + 1 => "Last Year".into(),
        _ => format("%Y"),
    }
}

/// Days since a fixed date, in the proleptic Gregorian calendar.
fn day_number(date: &DateTime) -> i64 {
    let year = i64::from(date.year()) - 1;
    year * 365 + year / 4 - year / 100 + year / 400 + i64::from(date.day_of_year())
}
