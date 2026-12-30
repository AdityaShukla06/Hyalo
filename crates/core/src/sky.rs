//! Sunrise, sunset and the phase of the moon, worked out from a town's position. Nothing is asked online.
//! The sun follows the sunrise equation NOAA uses (about a minute off); the moon its mean cycle (half a day off).
use crate::date::Date;
use std::f64::consts::PI;

/// The sun on one day. Times are seconds since 1970, UTC.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sun {
    Day {
        rise: i64,
        set: i64,
    },
    /// It does not set (`true`) or does not rise (`false`) that day.
    Polar(bool),
}
impl Sun {
    /// How long it is up, in seconds.
    pub fn length(&self) -> i64 {
        match *self {
            Sun::Day { rise, set } => set - rise,
            Sun::Polar(up) => up as i64 * 86_400,
        }
    }
}

fn rad(d: f64) -> f64 {
    d * PI / 180.0
}
fn deg(r: f64) -> f64 {
    r * 180.0 / PI
}
const J1970: f64 = 2_440_587.5;
const J2000: f64 = 2_451_545.0;

/// The sun on the day `date` at latitude `lat` and longitude `lon` (east is positive).
pub fn sun(date: Date, lat: f64, lon: f64) -> Sun {
    // Days since noon on 1 January 2000, at the place's noon.
    let jd = date.days() as f64 + J1970 + 0.5;
    let n = (jd - J2000 + 0.0008).round();
    let j = n - lon / 360.0;
    let m = (357.5291 + 0.985_600_28 * j).rem_euclid(360.0);
    let c = 1.9148 * rad(m).sin() + 0.02 * rad(2.0 * m).sin() + 0.0003 * rad(3.0 * m).sin();
    let l = (m + c + 180.0 + 102.9372).rem_euclid(360.0);
    let transit = J2000 + j + 0.0053 * rad(m).sin() - 0.0069 * rad(2.0 * l).sin();
    let dec = (rad(l).sin() * rad(23.4397).sin()).asin();
    // The sun's centre 0.833° below the horizon: refraction and its own size.
    let cos_w = (rad(-0.833).sin() - rad(lat).sin() * dec.sin()) / (rad(lat).cos() * dec.cos());
    if cos_w <= -1.0 {
        return Sun::Polar(true);
    }
    if cos_w >= 1.0 {
        return Sun::Polar(false);
    }
    let w = deg(cos_w.acos()) / 360.0;
    let unix = |jd: f64| ((jd - J1970) * 86_400.0).round() as i64;
    Sun::Day { rise: unix(transit - w), set: unix(transit + w) }
}

/// How far the moon is through its cycle at `utc`: 0 new, 0.5 full.
pub fn moon_age(utc: i64) -> f64 {
    const MONTH: f64 = 29.530_588_853;
    // A new moon on 6 January 2000 at 18:14 UTC.
    let jd = utc as f64 / 86_400.0 + J1970;
    ((jd - 2_451_550.26) / MONTH).rem_euclid(1.0)
}
/// How much of it is lit, 0 to 1.
pub fn moon_lit(age: f64) -> f64 {
    (1.0 - (2.0 * PI * age).cos()) / 2.0
}
/// The name of the phase, in English.
pub fn moon_name(age: f64) -> &'static str {
    const NAMES: [&str; 8] = ["New moon", "Waxing crescent", "First quarter", "Waxing gibbous", "Full moon", "Waning gibbous", "Last quarter", "Waning crescent"];
    NAMES[((age * 8.0).round() as usize) % 8]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hm(utc: i64, offset_h: i64) -> i64 {
        (utc + offset_h * 3600).rem_euclid(86_400) / 60
    }
    fn near(got: i64, h: i64, m: i64) {
        let want = h * 60 + m;
        assert!((got - want).abs() <= 3, "{}:{:02} instead of {h}:{m:02}", got / 60, got % 60);
    }

    #[test]
    fn london_at_midsummer() {
        // 4:43 and 21:21 summer time on 21 June 2024.
        let Sun::Day { rise, set } = sun(Date::new(2024, 6, 21), 51.5074, -0.1278) else { panic!() };
        near(hm(rise, 1), 4, 43);
        near(hm(set, 1), 21, 21);
        assert!((sun(Date::new(2024, 6, 21), 51.5074, -0.1278).length() - (16 * 3600 + 38 * 60)).abs() < 300);
    }

    #[test]
    fn delhi_in_winter_and_sydney_in_summer() {
        // 7:10 and 17:28 Indian time on 21 December 2024.
        let Sun::Day { rise, set } = sun(Date::new(2024, 12, 21), 28.6139, 77.209) else { panic!() };
        near(hm(rise, 0) + 330, 7, 10);
        near(hm(set, 0) + 330, 17, 28);
        // 5:47 and 20:09 summer time on 1 January 2025 in Sydney.
        let Sun::Day { rise, set } = sun(Date::new(2025, 1, 1), -33.8688, 151.2093) else { panic!() };
        near(hm(rise, 11), 5, 47);
        near(hm(set, 11), 20, 9);
    }

    #[test]
    fn polar_night_and_midnight_sun() {
        assert_eq!(sun(Date::new(2026, 12, 21), 69.65, 18.96), Sun::Polar(false));
        assert_eq!(sun(Date::new(2026, 6, 21), 69.65, 18.96), Sun::Polar(true));
        assert_eq!(Sun::Polar(false).length(), 0);
    }

    #[test]
    fn moon_phases_on_known_dates() {
        let at = |d: Date, h: i64, m: i64| d.at(h * 60 + m);
        // New moon (an annular eclipse) on 17 February 2026 at 12:01 UTC.
        let a = moon_age(at(Date::new(2026, 2, 17), 12, 1));
        assert!(a < 0.035 || a > 0.965, "{a}");
        // Full moon on 23 April 2024 at 23:49 UTC.
        let f = moon_age(at(Date::new(2024, 4, 23), 23, 49));
        assert!((f - 0.5).abs() < 0.035, "{f}");
        assert_eq!(moon_name(f), "Full moon");
        assert!(moon_lit(f) > 0.98 && moon_lit(0.0) < 0.01);
        assert_eq!(moon_name(0.25), "First quarter");
        assert_eq!(moon_name(0.99), "New moon");
    }
}
