//! What each feature costs, as measured by `scripts/cost.ps1` on one machine. The numbers are built into the program
//! (`costs.tsv`, written by the script) and shown as "typical": Windows cannot say how much of one process belongs to
//! one feature.
use crate::config::Config;
use crate::features::{self as reg, Feature};

/// Memory in MB, processor in percent of one core, graphics in percent.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Load {
    pub mem: f32,
    pub cpu: f32,
    pub gpu: f32,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cost {
    pub rest: Load,
    /// While it does something; `None` when that is the same.
    pub busy: Option<Load>,
}

const TABLE: &str = include_str!("costs.tsv");

fn parse(line: &str) -> Option<(&str, Cost)> {
    if line.starts_with('#') {
        return None;
    }
    let mut p = line.split('\t');
    let id = p.next().filter(|s| !s.is_empty())?;
    let n: Vec<Option<f32>> = p.map(|s| s.trim().parse::<f32>().ok().filter(|v| v.is_finite())).collect();
    let load = |i: usize| Some(Load { mem: (*n.get(i)?)?, cpu: (*n.get(i + 1)?)?, gpu: (*n.get(i + 2)?)? });
    Some((id, Cost { rest: load(0)?, busy: load(3) }))
}
/// The measured cost of a setting, or of an extra such as `surface.liquid`.
pub fn of(id: &str) -> Option<Cost> {
    TABLE.lines().filter_map(parse).find(|(i, _)| *i == id).map(|(_, c)| c)
}
/// A line of the head: `machine` or `date`.
pub fn note(key: &str) -> Option<&'static str> {
    TABLE.lines().filter_map(|l| l.strip_prefix("# ")?.split_once('\t')).find(|(k, _)| *k == key).map(|(_, v)| v.trim())
}

/// One number for sorting: a percent of a core weighs as much as ten megabytes, a percent of graphics as two.
pub fn weight(l: &Load) -> f32 {
    l.mem.max(0.0) + l.cpu.max(0.0) * 10.0 + l.gpu.max(0.0) * 2.0
}

/// What is on now and was measured, the dearest first.
pub fn on_now(c: &Config) -> Vec<(&'static Feature, Cost)> {
    let mut v: Vec<_> = reg::ALL.iter().filter(|f| f.is_feature() && reg::effective(c, f.id)).filter_map(|f| Some((f, of(f.id)?))).collect();
    v.sort_by(|a, b| weight(&b.1.rest).total_cmp(&weight(&a.1.rest)));
    v
}

/// Something that would help.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hint {
    pub id: &'static str,
    pub cost: Load,
}
/// At most three features whose switch is worth the trouble; none when nothing costs much.
pub fn hints(c: &Config) -> Vec<Hint> {
    on_now(c).into_iter().filter(|(_, c)| c.rest.mem >= 10.0 || c.rest.cpu >= 0.5 || c.rest.gpu >= 5.0).take(3).map(|(f, c)| Hint { id: f.id, cost: c.rest }).collect()
}

/// Memory without false precision: `None` under one megabyte, which is noise.
pub fn mb(v: f32) -> Option<u32> {
    (v >= 1.0).then(|| if v >= 20.0 { (v / 5.0).round() as u32 * 5 } else { v.round() as u32 })
}
/// Percent to one decimal: `None` under a tenth, which is noise.
pub fn percent(v: f32) -> Option<f32> {
    (v >= 0.1).then(|| (v * 10.0).round() / 10.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_table_is_read_whole() {
        for l in TABLE.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
            let (id, c) = parse(l).unwrap_or_else(|| panic!("not understood: {l}"));
            let id = id.split_once(':').map_or(id, |x| x.0);
            assert!(reg::find(id).is_some() || id.starts_with("surface.") || id.starts_with("extra."), "unknown: {id}");
            assert!(c.rest.mem.abs() < 1000.0 && c.rest.cpu >= -5.0);
        }
        assert!(note("machine").is_some() && note("date").is_some());
    }
    #[test]
    fn noise_is_not_a_number() {
        assert_eq!((mb(0.3), mb(-2.0), mb(3.4), mb(112.0)), (None, None, Some(3), Some(110)));
        assert_eq!((percent(0.04), percent(0.26)), (None, Some(0.3)));
    }
    #[test]
    fn lines_that_are_broken_are_left_out() {
        assert!(parse("a\t1\t2").is_none() && parse("# x\t1").is_none() && parse("").is_none() && parse("a\t1\tnan\t0").is_none());
        assert_eq!(parse("a\t1\t2\t3").unwrap().1.busy, None);
        assert_eq!(parse("a\t1\t2\t3\t4\t5\t6").unwrap().1.busy, Some(Load { mem: 4.0, cpu: 5.0, gpu: 6.0 }));
    }
    #[test]
    fn only_what_is_on_is_listed_and_sorted() {
        let mut c = Config::default();
        let v = on_now(&c);
        assert!(v.windows(2).all(|p| weight(&p[0].1.rest) >= weight(&p[1].1.rest)));
        assert!(hints(&c).len() <= 3);
        reg::all_off(&mut c);
        assert!(on_now(&c).is_empty() && hints(&c).is_empty());
    }
}
