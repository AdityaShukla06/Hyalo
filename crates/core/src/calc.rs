//! The calculator inside search and the calculator widget: `2*(3+4)`, `sqrt(2)`, `15% of 80`, `80 + 15%`,
//! and units: `5 km in mi`, `100 f to c`, `2 GiB in MB`, `90 min in h`.

pub fn eval(src: &str) -> Option<f64> {
    let s = src.trim().trim_end_matches('=').replace(',', ".").replace('×', "*").replace('÷', "/").replace(" of ", "*").replace(" z ", "*");
    if !s.chars().any(|c| c.is_ascii_digit()) && !s.contains("pi") {
        return None;
    }
    // A bare number is not a calculation.
    if s.parse::<f64>().is_ok() {
        return None;
    }
    let mut p = P { c: s.chars().filter(|c| !c.is_whitespace()).collect(), i: 0, depth: 0, pct: false };
    let v = p.sum()?;
    (p.i == p.c.len() && v.is_finite()).then_some(v)
}

pub fn show(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    let s = format!("{v:.10}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    // What rounds away to nothing has no sign either: `1-0.9-0.1` is a hair below zero.
    if s == "-0" { "0" } else { s }.to_string()
}

/// What a unit measures, how many of the base unit one is, and where its zero is (for temperatures).
struct Unit {
    names: &'static [&'static str],
    show: &'static str,
    of: u8,
    factor: f64,
    zero: f64,
}
const fn u(names: &'static [&'static str], show: &'static str, of: u8, factor: f64) -> Unit {
    Unit { names, show, of, factor, zero: 0.0 }
}
const LENGTH: u8 = 0;
const WEIGHT: u8 = 1;
const HEAT: u8 = 2;
const DATA: u8 = 3;
const TIME: u8 = 4;
static UNITS: &[Unit] = &[
    u(&["mm"], "mm", LENGTH, 0.001),
    u(&["cm"], "cm", LENGTH, 0.01),
    u(&["m", "metre", "metres", "meter", "meters"], "m", LENGTH, 1.0),
    u(&["km"], "km", LENGTH, 1000.0),
    u(&["in", "inch", "inches", "\""], "in", LENGTH, 0.0254),
    u(&["ft", "foot", "feet", "'"], "ft", LENGTH, 0.3048),
    u(&["yd", "yard", "yards"], "yd", LENGTH, 0.9144),
    u(&["mi", "mile", "miles"], "mi", LENGTH, 1609.344),
    u(&["nmi"], "nmi", LENGTH, 1852.0),
    u(&["mg"], "mg", WEIGHT, 0.001),
    u(&["g", "gram", "grams"], "g", WEIGHT, 1.0),
    u(&["kg", "kilo", "kilos"], "kg", WEIGHT, 1000.0),
    u(&["t", "tonne", "tonnes"], "t", WEIGHT, 1_000_000.0),
    u(&["oz", "ounce", "ounces"], "oz", WEIGHT, 28.349_523_125),
    u(&["lb", "lbs", "pound", "pounds"], "lb", WEIGHT, 453.592_37),
    u(&["st", "stone"], "st", WEIGHT, 6_350.293_18),
    Unit { names: &["c", "°c", "celsius"], show: "°C", of: HEAT, factor: 1.0, zero: 273.15 },
    Unit { names: &["f", "°f", "fahrenheit"], show: "°F", of: HEAT, factor: 5.0 / 9.0, zero: 459.67 },
    Unit { names: &["k", "kelvin"], show: "K", of: HEAT, factor: 1.0, zero: 0.0 },
    u(&["bit", "bits"], "bit", DATA, 0.125),
    u(&["byte", "bytes"], "B", DATA, 1.0),
    u(&["kb"], "kB", DATA, 1e3),
    u(&["mb"], "MB", DATA, 1e6),
    u(&["gb"], "GB", DATA, 1e9),
    u(&["tb"], "TB", DATA, 1e12),
    u(&["kib"], "KiB", DATA, 1024.0),
    u(&["mib"], "MiB", DATA, 1_048_576.0),
    u(&["gib"], "GiB", DATA, 1_073_741_824.0),
    u(&["tib"], "TiB", DATA, 1_099_511_627_776.0),
    u(&["ms"], "ms", TIME, 0.001),
    u(&["s", "sec", "secs", "second", "seconds"], "s", TIME, 1.0),
    u(&["min", "mins", "minute", "minutes"], "min", TIME, 60.0),
    u(&["h", "hr", "hrs", "hour", "hours"], "h", TIME, 3600.0),
    u(&["d", "day", "days"], "d", TIME, 86_400.0),
    u(&["wk", "week", "weeks"], "wk", TIME, 604_800.0),
    u(&["yr", "year", "years"], "yr", TIME, 31_557_600.0),
];
fn unit(name: &str) -> Option<&'static Unit> {
    let n = name.trim().to_lowercase();
    UNITS.iter().find(|u| u.names.contains(&n.as_str()))
}

/// `5 km in mi` → the number in the other unit and how that unit is written.
pub fn convert(src: &str) -> Option<(f64, &'static str)> {
    let s = src.trim().to_lowercase();
    let (left, right) = [" in ", " to ", " = ", " na ", " w "].iter().find_map(|w| s.split_once(w))?;
    let to = unit(right)?;
    // The unit is what follows the number.
    let left = left.trim();
    let cut = left.rfind(|c: char| c.is_ascii_digit() || c == ')' || c == '.' || c == ' ').map_or(0, |i| i + 1);
    let (num, name) = left.split_at(cut);
    let from = unit(name)?;
    if from.of != to.of {
        return None;
    }
    let n = num.trim();
    let v = n.replace(',', ".").parse::<f64>().ok().or_else(|| eval(n))?;
    let base = (v + from.zero) * from.factor;
    let out = base / to.factor - to.zero;
    out.is_finite().then_some((out, to.show))
}

/// What the calculator widget shows for a line: a conversion, or the value of a sum.
pub fn answer(src: &str) -> Option<String> {
    if let Some((v, u)) = convert(src) {
        let r = if v.abs() >= 1000.0 { (v * 100.0).round() / 100.0 } else { (v * 1e6).round() / 1e6 };
        return Some(format!("{} {u}", show(r)));
    }
    eval(src).map(show)
}

struct P {
    c: Vec<char>,
    i: usize,
    depth: u32,
    /// The term just read ended in a percent sign.
    pct: bool,
}

impl P {
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }
    fn eat(&mut self, c: char) -> bool {
        let ok = self.peek() == Some(c);
        self.i += ok as usize;
        ok
    }
    fn sum(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > 64 {
            return None;
        }
        let mut v = self.product()?;
        loop {
            // `80 + 15%` is 80 and 15 percent of it, as on any pocket calculator.
            if self.eat('+') {
                let r = self.product()?;
                v += if self.pct { v * r } else { r }
            } else if self.eat('-') {
                let r = self.product()?;
                v -= if self.pct { v * r } else { r }
            } else {
                self.depth -= 1;
                return Some(v);
            }
        }
    }
    fn product(&mut self) -> Option<f64> {
        self.pct = false;
        let mut v = self.unary()?;
        loop {
            if self.eat('*') {
                self.pct = false;
                v *= self.unary()?
            } else if self.eat('/') {
                v /= self.unary()?
            } else if self.peek() == Some('(') {
                v *= self.unary()?
            } else {
                return Some(v);
            }
        }
    }
    fn unary(&mut self) -> Option<f64> {
        let mut neg = false;
        while let Some(c @ ('-' | '+')) = self.peek() {
            neg ^= c == '-';
            self.i += 1;
        }
        let v = self.power()?;
        Some(if neg { -v } else { v })
    }
    fn power(&mut self) -> Option<f64> {
        let mut b = self.atom()?;
        while self.eat('%') {
            b /= 100.0;
            self.pct = true;
        }
        if self.eat('^') {
            self.depth += 1;
            if self.depth > 64 {
                return None;
            }
            b = b.powf(self.unary()?);
            self.depth -= 1;
        }
        Some(b)
    }
    fn atom(&mut self) -> Option<f64> {
        if self.eat('(') {
            let v = self.sum()?;
            return self.eat(')').then_some(v);
        }
        let s = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
            self.i += 1;
        }
        if self.i > s {
            return self.c[s..self.i].iter().collect::<String>().parse().ok();
        }
        while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            self.i += 1;
        }
        let name: String = self.c[s..self.i].iter().collect();
        match name.as_str() {
            "pi" => return Some(std::f64::consts::PI),
            "e" => return Some(std::f64::consts::E),
            _ => {}
        }
        if !self.eat('(') {
            return None;
        }
        let v = self.sum()?;
        if !self.eat(')') {
            return None;
        }
        Some(match name.as_str() {
            "sqrt" => v.sqrt(),
            "sin" => v.sin(),
            "cos" => v.cos(),
            "tan" => v.tan(),
            "ln" => v.ln(),
            "log" => v.log10(),
            "abs" => v.abs(),
            "round" => v.round(),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn works() {
        let ok = |s: &str, v: &str| assert_eq!(eval(s).map(show).as_deref(), Some(v), "{s}");
        ok("2*(3+4)", "14");
        ok("2+3*4-1", "13");
        ok("-2^2", "-4");
        ok("15% of 80", "12");
        ok("1,5 * 2", "3");
        ok("0.1+0.2", "0.3");
        ok("sqrt(2)*10", "14.1421356237");
        ok("2(3)", "6");
        for bad in ["42", "disc", "3+", "1/0", "c++", "2026-", "x64"] {
            assert_eq!(eval(bad), None, "{bad}");
        }
        assert_eq!(eval(&"(".repeat(100_000)), None);
        assert_eq!(eval(&"2^".repeat(100_000)), None);
        ok("2^3^2", "512");
        ok("1-0.9-0.1", "0");
        ok("-sin(pi)", "0");
    }
    #[test]
    fn percentages_as_on_a_pocket_calculator() {
        let ok = |s: &str, v: &str| assert_eq!(eval(s).map(show).as_deref(), Some(v), "{s}");
        ok("80 + 15%", "92");
        ok("200 - 10%", "180");
        ok("50%*8", "4");
        ok("100 + 2*10%", "120");
        ok("10 + 5", "15");
        ok("3 * 50%", "1.5");
    }
    #[test]
    fn units() {
        let ok = |s: &str, v: &str| assert_eq!(answer(s).as_deref(), Some(v), "{s}");
        ok("5 km in mi", "3.106856 mi");
        ok("100 f to c", "37.777778 °C");
        ok("0 c in f", "32 °F");
        ok("-40 c in f", "-40 °F");
        ok("300 k in c", "26.85 °C");
        ok("2 gib in mb", "2147.48 MB");
        ok("90 min in h", "1.5 h");
        ok("1 lb in kg", "0.453592 kg");
        ok("6 ft to cm", "182.88 cm");
        ok("2*3 kg in g", "6000 g");
        ok("1,5 h in min", "90 min");
        assert_eq!(convert("5 km in kg"), None, "length is not weight");
        assert_eq!(convert("5 parsecs in km"), None);
        assert_eq!(answer("2+2").as_deref(), Some("4"));
    }
}
