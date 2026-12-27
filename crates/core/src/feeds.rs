//! Parsers for the few things that come from the network, and for Steam's own files.
use crate::date::Date;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Town {
    pub name: String,
    pub region: String,
    pub lat: f64,
    pub lon: f64,
}

/// Open-Meteo's geocoding answer: every town of that name, so the user can pick.
pub fn towns(json: &str) -> Vec<Town> {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    let s = |x: &Value, k: &str| x.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    v["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| {
            let region = [s(t, "admin1"), s(t, "country")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
            Some(Town { name: s(t, "name"), region, lat: t["latitude"].as_f64()?, lon: t["longitude"].as_f64()? })
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sky {
    Clear,
    Partly,
    Cloudy,
    Fog,
    Rain,
    Snow,
    Storm,
}

pub fn sky(code: i64) -> Sky {
    match code {
        0 | 1 => Sky::Clear,
        2 => Sky::Partly,
        45 | 48 => Sky::Fog,
        51..=67 | 80..=82 => Sky::Rain,
        71..=77 | 85 | 86 => Sky::Snow,
        95.. => Sky::Storm,
        _ => Sky::Cloudy,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Weather {
    pub temp: f32,
    pub feels: f32,
    pub wind: f32,
    pub humidity: f32,
    pub sky: Sky,
    pub day: bool,
    /// Local hour, temperature, sky, chance of rain.
    pub hours: Vec<(u8, f32, Sky, f32)>,
    /// Date, low, high, sky.
    pub days: Vec<(Date, f32, f32, Sky)>,
}

pub fn weather(json: &str) -> Option<Weather> {
    let v: Value = serde_json::from_str(json).ok()?;
    let c = v.get("current")?;
    let f = |x: &Value| x.as_f64().unwrap_or(0.0) as f32;
    let now = c["time"].as_str()?;
    let h = &v["hourly"];
    let hours = h["time"]
        .as_array()?
        .iter()
        .enumerate()
        .filter(|(_, t)| t.as_str().is_some_and(|t| t >= now.get(..13).unwrap_or(now)))
        .take(24)
        .filter_map(|(i, t)| Some((t.as_str()?.get(11..13)?.parse().ok()?, f(&h["temperature_2m"][i]), sky(h["weather_code"][i].as_i64()?), f(&h["precipitation_probability"][i]))))
        .collect();
    let d = &v["daily"];
    let days = d["time"]
        .as_array()?
        .iter()
        .enumerate()
        .filter_map(|(i, t)| Some((Date::parse(t.as_str()?)?, f(&d["temperature_2m_min"][i]), f(&d["temperature_2m_max"][i]), sky(d["weather_code"][i].as_i64()?))))
        .collect();
    Some(Weather {
        temp: f(&c["temperature_2m"]),
        feels: f(&c["apparent_temperature"]),
        wind: f(&c["wind_speed_10m"]),
        humidity: f(&c["relative_humidity_2m"]),
        sky: sky(c["weather_code"].as_i64()?),
        day: c["is_day"].as_i64() != Some(0),
        hours,
        days,
    })
}

/// The town OpenStreetMap's Nominatim names for a position: its city, town or village, and the state and country.
pub fn place(json: &str, lat: f64, lon: f64) -> Option<Town> {
    let v: Value = serde_json::from_str(json).ok()?;
    let a = v.get("address")?;
    let s = |k: &str| a.get(k).and_then(Value::as_str).filter(|x| !x.is_empty());
    let name = ["city", "town", "village", "municipality", "suburb", "county", "state_district", "state"].iter().find_map(|k| s(k))?.to_string();
    let region = [s("state"), s("country")].into_iter().flatten().filter(|r| *r != name).collect::<Vec<_>>().join(", ");
    Some(Town { name, region, lat, lon })
}
/// How far apart two places are, in kilometres.
pub fn km(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (la1, la2) = (a.0.to_radians(), b.0.to_radians());
    let (dla, dlo) = ((b.0 - a.0).to_radians(), (b.1 - a.1).to_radians());
    let h = (dla / 2.0).sin().powi(2) + la1.cos() * la2.cos() * (dlo / 2.0).sin().powi(2);
    6371.0 * 2.0 * h.sqrt().asin()
}

/// Reference rates as Frankfurter hands them over: the base, the working day they are from, and each currency.
#[derive(Clone, Debug, PartialEq)]
pub struct Rates {
    pub base: String,
    pub date: Date,
    pub rates: Vec<(String, f64)>,
}
pub fn rates(json: &str) -> Option<Rates> {
    let v: Value = serde_json::from_str(json).ok()?;
    let mut rates: Vec<(String, f64)> = v["rates"].as_object()?.iter().filter_map(|(k, x)| Some((k.clone(), x.as_f64().filter(|r| *r > 0.0)?))).collect();
    rates.sort_by(|a, b| a.0.cmp(&b.0));
    Some(Rates { base: v["base"].as_str()?.to_string(), date: Date::parse(v["date"].as_str()?)?, rates })
}
/// The working day whose rates should be out at `utc`: the European Central Bank publishes them around 16:00
/// Central European time, on weekdays.
pub fn rates_due(utc: i64) -> Date {
    // 15:00 UTC is 16:00 in winter and later than it in summer, which only waits a little longer.
    let mut d = Date::of(utc - 15 * 3600);
    while d.weekday() >= 5 {
        d = d.add(-1);
    }
    d
}
/// Rates from `have` are worth asking again for at `utc`.
pub fn rates_stale(have: Date, utc: i64) -> bool {
    have < rates_due(utc)
}
/// The codes a currency widget knows, Indian rupee among them: those the European Central Bank publishes.
pub const CURRENCIES: &[&str] = &[
    "AUD", "BGN", "BRL", "CAD", "CHF", "CNY", "CZK", "DKK", "EUR", "GBP", "HKD", "HUF", "IDR", "ILS", "INR", "ISK", "JPY", "KRW", "MXN", "MYR", "NOK", "NZD", "PHP", "PLN", "RON", "SEK", "SGD", "THB",
    "TRY", "USD", "ZAR",
];
/// A list such as `usd, inr,gbp` cleaned to known codes, at most six.
pub fn currencies(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for c in text.split([',', ' ', ';']).map(|c| c.trim().to_uppercase()) {
        if CURRENCIES.contains(&c.as_str()) && !out.contains(&c) {
            out.push(c);
        }
    }
    out.truncate(6);
    out
}

/// The air quality now, by both indices Open-Meteo has.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Air {
    pub us: Option<f32>,
    pub eu: Option<f32>,
    pub pm25: Option<f32>,
}
pub fn air(json: &str) -> Option<Air> {
    let v: Value = serde_json::from_str(json).ok()?;
    let c = v.get("current")?;
    let f = |k: &str| c[k].as_f64().map(|x| x as f32);
    Some(Air { us: f("us_aqi"), eu: f("european_aqi"), pm25: f("pm2_5") })
}
/// How good an index value is, 0 (good) to 5 (worst), and its name in English. `us`: the US index, else the European one.
pub fn air_level(us: bool, v: f32) -> (u8, &'static str) {
    let us_steps = [(50.0, "Good"), (100.0, "Moderate"), (150.0, "Unhealthy for sensitive groups"), (200.0, "Unhealthy"), (300.0, "Very unhealthy")];
    let eu_steps = [(20.0, "Good"), (40.0, "Fair"), (60.0, "Moderate"), (80.0, "Poor"), (100.0, "Very poor")];
    let steps = if us { us_steps } else { eu_steps };
    for (n, (top, name)) in steps.iter().enumerate() {
        if v <= *top {
            return (n as u8, name);
        }
    }
    (5, if us { "Hazardous" } else { "Extremely poor" })
}

/// The public contributions calendar of a GitHub profile: `(date, level 0-4, count)`, oldest first.
pub fn contributions(html: &str) -> Vec<(Date, u8, u32)> {
    let attr = |tag: &str, k: &str| -> Option<String> {
        let s = tag.find(&format!("{k}=\""))? + k.len() + 2;
        Some(tag[s..].split('"').next()?.to_string())
    };
    let mut counts = std::collections::HashMap::new();
    for t in html.split("<tool-tip").skip(1) {
        let (Some(id), Some(text)) = (attr(t.split('>').next().unwrap_or(""), "for"), t.split('>').nth(1)) else { continue };
        let n = text.trim_start().split(' ').next().unwrap_or("").replace(',', "").parse::<u32>().unwrap_or(0);
        counts.insert(id, n);
    }
    let mut out: Vec<_> = html
        .split("<td")
        .skip(1)
        .filter_map(|t| {
            let tag = t.split('>').next()?;
            let date = Date::parse(&attr(tag, "data-date")?)?;
            let n = attr(tag, "id").and_then(|id| counts.get(&id).copied()).unwrap_or(0);
            Some((date, attr(tag, "data-level")?.parse().ok()?, n))
        })
        .collect();
    out.sort();
    out
}

/// `"key" "value"` pairs anywhere in a Valve KeyValues file.
pub fn vdf<'a>(text: &'a str, key: &str) -> Vec<&'a str> {
    text.lines()
        .filter_map(|l| {
            let mut q = l.split('"');
            q.next()?;
            let k = q.next()?;
            q.next()?;
            let v = q.next()?;
            k.eq_ignore_ascii_case(key).then_some(v)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn picks_a_london() {
        let t = towns(
            r#"{"results":[{"name":"London","admin1":"England","country":"United Kingdom","latitude":51.5,"longitude":-0.1},{"name":"London","admin1":"Ontario","country":"Canada","latitude":42.9,"longitude":-81.2}]}"#,
        );
        assert_eq!(t[1].region, "Ontario, Canada");
        assert!(towns("{}").is_empty() && towns("x").is_empty());
    }
    #[test]
    fn reads_weather() {
        let w = weather(
            r#"{"current":{"time":"2026-12-24T11:15","temperature_2m":5.1,"apparent_temperature":2.0,"wind_speed_10m":9,"relative_humidity_2m":80,"weather_code":61,"is_day":1},
          "hourly":{"time":["2026-12-24T10:00","2026-12-24T11:00","2026-12-24T12:00"],"temperature_2m":[4,5,6],"weather_code":[3,61,0],"precipitation_probability":[1,2,3]},
          "daily":{"time":["2026-12-24"],"temperature_2m_min":[1],"temperature_2m_max":[7],"weather_code":[95]}}"#,
        )
        .unwrap();
        assert_eq!((w.sky, w.hours.len(), w.hours[0].0, w.days[0].3), (Sky::Rain, 2, 11, Sky::Storm));
        assert!(weather("{}").is_none());
    }
    #[test]
    fn reads_contributions() {
        let h = r#"<td data-date="2026-12-24" id="d-0-1" data-level="3" role="x"></td><td data-date="2026-12-23" id="d-0-0" data-level="0"></td>
          <tool-tip id="t1" for="d-0-1" x>13 contributions on December 24th.</tool-tip><tool-tip for="d-0-0">No contributions on December 23rd.</tool-tip>"#;
        assert_eq!(contributions(h), [(Date::new(2026, 12, 23), 0, 0), (Date::new(2026, 12, 24), 3, 13)]);
    }
    #[test]
    fn reads_steam() {
        assert_eq!(vdf("\"AppState\"\n{\n\t\"appid\"\t\t\"322170\"\n\t\"name\"\t\t\"Geometry Dash\"\n}", "name"), ["Geometry Dash"]);
    }

    #[test]
    fn rates_and_their_dates() {
        let r = rates(r#"{"amount":1.0,"base":"EUR","date":"2026-12-24","rates":{"USD":1.0695,"INR":99.3505,"X":-1}}"#).unwrap();
        assert_eq!((r.base.as_str(), r.date), ("EUR", Date::new(2026, 12, 24)));
        assert_eq!(r.rates, vec![("INR".to_string(), 99.3505), ("USD".into(), 1.0695)]);
        assert_eq!(rates("{}"), None);
        let at = |d: Date, h: i64| d.at(h * 60);
        // Thursday 24 December: before 16:00 the rates of Wednesday are the newest, after it Thursday's.
        assert_eq!(rates_due(at(Date::new(2026, 12, 24), 14)), Date::new(2026, 12, 23));
        assert_eq!(rates_due(at(Date::new(2026, 12, 24), 16)), Date::new(2026, 12, 24));
        // Over the weekend Friday's stay the newest, until Monday afternoon.
        assert_eq!(rates_due(at(Date::new(2026, 12, 27), 12)), Date::new(2026, 12, 25));
        assert_eq!(rates_due(at(Date::new(2026, 12, 28), 10)), Date::new(2026, 12, 25));
        assert!(!rates_stale(Date::new(2026, 12, 25), at(Date::new(2026, 12, 27), 20)));
        assert!(rates_stale(Date::new(2026, 12, 24), at(Date::new(2026, 12, 28), 16)));
        assert_eq!(currencies("usd, inr,xyz ,usd"), vec!["USD".to_string(), "INR".into()]);
        assert!(CURRENCIES.contains(&"INR"));
    }

    #[test]
    fn a_position_gets_its_town() {
        let j = r#"{"name":"Lucknow","address":{"city":"Lucknow","county":"Lucknow","state":"Uttar Pradesh","country":"India","country_code":"in"}}"#;
        let t = place(j, 26.76, 80.94).unwrap();
        assert_eq!((t.name.as_str(), t.region.as_str(), t.lat), ("Lucknow", "Uttar Pradesh, India", 26.76));
        let village = r#"{"address":{"village":"Ruhpolding","state":"Bavaria","country":"Germany"}}"#;
        assert_eq!(place(village, 47.7, 12.6).unwrap().name, "Ruhpolding");
        assert_eq!(place("{}", 0.0, 0.0), None);
        // Lucknow to Kanpur is about 73 km; the same place is no distance.
        assert!((km((26.8467, 80.9462), (26.4499, 80.3319)) - 73.0).abs() < 3.0);
        assert!(km((10.0, 10.0), (10.0, 10.0)) < 1e-9);
    }

    #[test]
    fn air_quality() {
        let a = air(r#"{"current":{"time":"2026-12-27T04:00","us_aqi":170,"european_aqi":83,"pm2_5":98.4}}"#).unwrap();
        assert_eq!((a.us, a.eu), (Some(170.0), Some(83.0)));
        assert_eq!(air_level(true, 170.0), (3, "Unhealthy"));
        assert_eq!(air_level(false, 83.0), (4, "Very poor"));
        assert_eq!(air_level(true, 12.0).0, 0);
        assert_eq!(air_level(true, 400.0), (5, "Hazardous"));
        assert_eq!(air("{}"), None);
    }
}
