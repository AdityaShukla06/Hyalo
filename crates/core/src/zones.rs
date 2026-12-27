//! Time in other places, by the rules Windows keeps for each time zone (`TIME_ZONE_INFORMATION`). The platform
//! reads a zone's rule for a year; what the clock shows at a moment is worked out here.
use crate::date::Date;

/// When daylight saving begins or ends, as Windows writes it: in the month `month`, the `week`-th (5: the last)
/// `weekday` (0: Sunday), or with `year` set, that very day. `secs` after midnight, on the clock that was going
/// until then.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub year: i32,
    pub month: u8,
    pub week: u8,
    pub weekday: u8,
    pub day: u8,
    pub secs: i64,
}
impl Change {
    /// The day it falls on in a year.
    pub fn date(&self, year: i32) -> Date {
        if self.year != 0 {
            return Date::new(year, self.month, self.day.max(1));
        }
        let first = Date::new(year, self.month, 1);
        // `Date::weekday` counts from Monday; Windows from Sunday.
        let sunday_based = (first.weekday() + 1) % 7;
        let to_first = (self.weekday as i64 - sunday_based as i64).rem_euclid(7);
        let mut d = first.add(to_first + 7 * (self.week.clamp(1, 5) as i64 - 1));
        while d.m != self.month {
            d = d.add(-7);
        }
        d
    }
}

/// The rule of one zone for one year. Minutes as Windows has them: UTC = local time + bias.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rule {
    pub bias: i64,
    pub std_bias: i64,
    pub dst_bias: i64,
    /// Back to standard time, and on to daylight saving time. Both or neither.
    pub to_std: Option<Change>,
    pub to_dst: Option<Change>,
}
impl Rule {
    /// Is it daylight saving time at `utc` (seconds since 1970)?
    pub fn dst(&self, utc: i64) -> bool {
        let (Some(to_std), Some(to_dst)) = (self.to_std, self.to_dst) else { return false };
        if to_std.month == 0 || to_dst.month == 0 {
            return false;
        }
        let year = Date::of(utc - (self.bias + self.std_bias) * 60).y;
        // The start is written on the standard clock, the end on the daylight clock.
        let start = to_dst.date(year).at(0) + to_dst.secs + (self.bias + self.std_bias) * 60;
        let end = to_std.date(year).at(0) + to_std.secs + (self.bias + self.dst_bias) * 60;
        if start < end {
            utc >= start && utc < end
        } else {
            // South of the equator summer spans the new year.
            utc >= start || utc < end
        }
    }
    /// Seconds to add to UTC for the local time there.
    pub fn offset(&self, utc: i64) -> i64 {
        -(self.bias + if self.dst(utc) { self.dst_bias } else { self.std_bias }) * 60
    }
    /// Local seconds there at `utc`.
    pub fn local(&self, utc: i64) -> i64 {
        utc + self.offset(utc)
    }
}

/// `+5:30`, `−3`, the difference between two offsets in seconds, for "3 h ahead" and the like.
pub fn difference(there: i64, here: i64) -> String {
    let m = (there - here) / 60;
    let sign = if m < 0 { "−" } else { "+" };
    let (h, mm) = (m.abs() / 60, m.abs() % 60);
    if mm == 0 {
        format!("{sign}{h} h")
    } else {
        format!("{sign}{h}:{mm:02} h")
    }
}

/// Cities to choose a second clock by, with the Windows id of their zone.
pub const CITIES: &[(&str, &str)] = &[
    ("Amsterdam", "W. Europe Standard Time"),
    ("Anchorage", "Alaskan Standard Time"),
    ("Athens", "GTB Standard Time"),
    ("Auckland", "New Zealand Standard Time"),
    ("Bangalore", "India Standard Time"),
    ("Bangkok", "SE Asia Standard Time"),
    ("Beijing", "China Standard Time"),
    ("Berlin", "W. Europe Standard Time"),
    ("Buenos Aires", "Argentina Standard Time"),
    ("Cairo", "Egypt Standard Time"),
    ("Chicago", "Central Standard Time"),
    ("Delhi", "India Standard Time"),
    ("Denver", "Mountain Standard Time"),
    ("Dhaka", "Bangladesh Standard Time"),
    ("Dubai", "Arabian Standard Time"),
    ("Hong Kong", "China Standard Time"),
    ("Honolulu", "Hawaiian Standard Time"),
    ("Istanbul", "Turkey Standard Time"),
    ("Jakarta", "SE Asia Standard Time"),
    ("Johannesburg", "South Africa Standard Time"),
    ("Karachi", "Pakistan Standard Time"),
    ("Kathmandu", "Nepal Standard Time"),
    ("Kolkata", "India Standard Time"),
    ("Kraków", "Central European Standard Time"),
    ("Kyiv", "FLE Standard Time"),
    ("Lagos", "W. Central Africa Standard Time"),
    ("Lisbon", "GMT Standard Time"),
    ("London", "GMT Standard Time"),
    ("Los Angeles", "Pacific Standard Time"),
    ("Madrid", "Romance Standard Time"),
    ("Manila", "Singapore Standard Time"),
    ("Mexico City", "Central Standard Time (Mexico)"),
    ("Moscow", "Russian Standard Time"),
    ("Mumbai", "India Standard Time"),
    ("Nairobi", "E. Africa Standard Time"),
    ("New York", "Eastern Standard Time"),
    ("Paris", "Romance Standard Time"),
    ("Phoenix", "US Mountain Standard Time"),
    ("Reykjavík", "Greenwich Standard Time"),
    ("Rome", "W. Europe Standard Time"),
    ("San Francisco", "Pacific Standard Time"),
    ("São Paulo", "E. South America Standard Time"),
    ("Seoul", "Korea Standard Time"),
    ("Singapore", "Singapore Standard Time"),
    ("Stockholm", "W. Europe Standard Time"),
    ("Sydney", "AUS Eastern Standard Time"),
    ("Tehran", "Iran Standard Time"),
    ("Tokyo", "Tokyo Standard Time"),
    ("Toronto", "Eastern Standard Time"),
    ("UTC", "UTC"),
    ("Vancouver", "Pacific Standard Time"),
    ("Warsaw", "Central European Standard Time"),
];

/// Cities whose name starts with what was typed, then those that contain it.
pub fn find(q: &str) -> Vec<(&'static str, &'static str)> {
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    let mut v: Vec<_> = CITIES.iter().copied().filter(|(c, _)| c.to_lowercase().starts_with(&q)).collect();
    v.extend(CITIES.iter().copied().filter(|(c, _)| !c.to_lowercase().starts_with(&q) && c.to_lowercase().contains(&q)));
    v.truncate(6);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sunday(month: u8, week: u8, hour: i64) -> Option<Change> {
        Some(Change { month, week, weekday: 0, secs: hour * 3600, ..Default::default() })
    }
    const WARSAW: Rule = Rule { bias: -60, std_bias: 0, dst_bias: -60, to_std: None, to_dst: None };
    fn warsaw() -> Rule {
        Rule { to_std: sunday(10, 5, 3), to_dst: sunday(3, 5, 2), ..WARSAW }
    }
    fn new_york() -> Rule {
        Rule { bias: 300, std_bias: 0, dst_bias: -60, to_std: sunday(11, 1, 2), to_dst: sunday(3, 2, 2) }
    }
    fn sydney() -> Rule {
        Rule { bias: -600, std_bias: 0, dst_bias: -60, to_std: sunday(4, 1, 3), to_dst: sunday(10, 1, 2) }
    }
    fn utc(d: Date, h: i64, m: i64) -> i64 {
        d.at(h * 60 + m)
    }

    #[test]
    fn days_of_the_changes() {
        assert_eq!(sunday(3, 5, 2).unwrap().date(2026), Date::new(2026, 3, 29));
        assert_eq!(sunday(10, 5, 3).unwrap().date(2026), Date::new(2026, 10, 25));
        assert_eq!(sunday(3, 2, 2).unwrap().date(2026), Date::new(2026, 3, 8));
        assert_eq!(sunday(11, 1, 2).unwrap().date(2026), Date::new(2026, 11, 1));
        assert_eq!(sunday(4, 1, 3).unwrap().date(2026), Date::new(2026, 4, 5));
        assert_eq!(sunday(10, 1, 2).unwrap().date(2026), Date::new(2026, 10, 4));
        // A month with five Sundays and one with four, for "the last".
        assert_eq!(sunday(3, 5, 2).unwrap().date(2020), Date::new(2020, 3, 29));
        assert_eq!(sunday(2, 5, 2).unwrap().date(2026), Date::new(2026, 2, 22));
        let fixed = Change { year: 2026, month: 9, day: 6, ..Default::default() };
        assert_eq!(fixed.date(2026), Date::new(2026, 9, 6));
    }

    #[test]
    fn europe_changes_at_one_in_the_morning_utc() {
        let r = warsaw();
        let spring = Date::new(2026, 3, 29);
        assert_eq!(r.offset(utc(spring, 0, 59)), 3600);
        assert_eq!(r.offset(utc(spring, 1, 0)), 7200);
        // 01:59 local before the change is 00:59 UTC; a minute later it is 03:00 local.
        assert_eq!(crate::date::minutes(r.local(utc(spring, 0, 59))), 60 + 59);
        assert_eq!(crate::date::minutes(r.local(utc(spring, 1, 0))), 3 * 60);
        let autumn = Date::new(2026, 10, 25);
        assert_eq!(r.offset(utc(autumn, 0, 59)), 7200);
        assert_eq!(r.offset(utc(autumn, 1, 0)), 3600);
        assert_eq!(r.offset(utc(Date::new(2026, 7, 1), 12, 0)), 7200);
        assert_eq!(r.offset(utc(Date::new(2026, 12, 27), 12, 0)), 3600);
    }

    #[test]
    fn new_york_changes_at_two_local() {
        let r = new_york();
        let spring = Date::new(2026, 3, 8);
        assert_eq!(r.offset(utc(spring, 6, 59)), -5 * 3600);
        assert_eq!(r.offset(utc(spring, 7, 0)), -4 * 3600);
        let autumn = Date::new(2026, 11, 1);
        assert_eq!(r.offset(utc(autumn, 5, 59)), -4 * 3600);
        assert_eq!(r.offset(utc(autumn, 6, 0)), -5 * 3600);
    }

    #[test]
    fn sydney_has_summer_over_the_new_year() {
        let r = sydney();
        assert_eq!(r.offset(utc(Date::new(2026, 1, 15), 0, 0)), 11 * 3600);
        assert_eq!(r.offset(utc(Date::new(2026, 7, 15), 0, 0)), 10 * 3600);
        // 03:00 summer time on 5 April is 16:00 UTC the day before.
        assert_eq!(r.offset(utc(Date::new(2026, 4, 4), 15, 59)), 11 * 3600);
        assert_eq!(r.offset(utc(Date::new(2026, 4, 4), 16, 0)), 10 * 3600);
        // 02:00 standard time on 4 October is 16:00 UTC the day before.
        assert_eq!(r.offset(utc(Date::new(2026, 10, 3), 15, 59)), 10 * 3600);
        assert_eq!(r.offset(utc(Date::new(2026, 10, 3), 16, 0)), 11 * 3600);
    }

    #[test]
    fn no_daylight_saving_and_half_hours() {
        let india = Rule { bias: -330, ..Default::default() };
        assert_eq!(india.offset(utc(Date::new(2026, 7, 1), 0, 0)), 5 * 3600 + 1800);
        assert!(!WARSAW.dst(0));
        assert_eq!(difference(19800, 3600), "+4:30 h");
        assert_eq!(difference(-5 * 3600, 3600), "−6 h");
        assert_eq!(find("to").first().map(|c| c.0), Some("Tokyo"));
        assert!(find("york").iter().any(|c| c.0 == "New York"));
        assert!(find("").is_empty());
    }
}
