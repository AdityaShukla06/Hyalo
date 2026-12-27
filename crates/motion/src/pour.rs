//! A window pouring into its button on the bar (T11), worked out as paths the compositor plays by itself.
//!
//! The window is cut into strips across the way to the bar. First a funnel forms in place, then the whole window
//! slides down it at one speed, so the strips stay joined: each strip's width and middle depend only on how far it
//! has come between the window's far edge and the button. Tried and measured in docs/liquid-minimise.md.

/// A rectangle in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// A value over time: cubic pieces, each `(start, [a, b, c, d])` meaning `a + b t + c t² + d t³` with `t` counted from
/// its start, in seconds; then `last` from `end` on.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pub pieces: Vec<(f32, [f32; 4])>,
    pub end: f32,
    pub last: f32,
}

impl Path {
    /// The value at `t` seconds.
    pub fn at(&self, t: f32) -> f32 {
        if t >= self.end {
            return self.last;
        }
        let Some((s, c)) = self.pieces.iter().rev().find(|(s, _)| *s <= t).or(self.pieces.first()) else { return self.last };
        let u = (t - s).max(0.0);
        c[0] + c[1] * u + c[2] * u * u + c[3] * u * u * u
    }
}

/// One strip: the part of the window it shows (from the seen window's top left), where its top left goes, how much
/// it is squeezed across the way (1 as it was) round its middle, and how clear it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Strip {
    pub source: Area,
    pub x: Path,
    pub y: Path,
    pub squeeze: Path,
    pub clear: Path,
}

pub struct Plan {
    /// Strips are columns (the bar at a side): they are squeezed upright instead of across.
    pub columns: bool,
    pub strips: Vec<Strip>,
}

/// How long the funnel takes to form, and the slide from the window's far edge to the button.
pub const FORM: f32 = 0.12;
pub const SLIDE: f32 = 0.30;

/// The pour of a window seen at `seen` into the button at `to`. `back`: the bar is above or to the left. `columns`:
/// the bar is at a side.
pub fn plan(seen: Area, to: Area, back: bool, columns: bool) -> Plan {
    // In a frame where the bar is below: `across` and `along` the way to it.
    let s = if back { -1.0 } else { 1.0 };
    let (a0, w, along) = if columns { (seen.y, seen.h, (seen.x, seen.w)) } else { (seen.x, seen.w, (seen.y, seen.h)) };
    let (h, b0) = (along.1, if back { -(along.0 + along.1) } else { along.0 });
    let (bc, bv, bw) = if columns { (to.y + to.h / 2.0, s * (to.x + to.w / 2.0), to.h * 0.9) } else { (to.x + to.w / 2.0, s * (to.y + to.h / 2.0), to.w * 0.9) };
    if w < 2.0 || h < 2.0 {
        return Plan { columns, strips: vec![] };
    }
    let span = (bv - b0).max(h * 0.6);
    let speed = span / SLIDE;
    let du = speed / span;
    let cx0 = a0 + w / 2.0;
    let narrow = (w - bw.min(w)) / w;
    // In u, from the far edge (0) to the button (1): width as a share of `w`, and the middle across.
    let width = [1.0, -2.0 * narrow, narrow, 0.0];
    let mid = [cx0, 0.0, 3.0 * (bc - cx0), -2.0 * (bc - cx0)];
    let n = ((h / 14.0) as usize).clamp(12, 40);
    let hs = h / n as f32;
    let strips = (0..n)
        .map(|i| {
            let (f0, f1) = ((i as f32 * hs).round(), ((i + 1) as f32 * hs).round());
            let size = f1 - f0;
            let start = b0 + f0;
            let u0 = (start + size / 2.0 - b0) / span;
            let slide = ((bv - (start + size / 2.0)) / speed).max(0.02);
            let (w0, m0) = (poly(width, u0), poly(mid, u0));
            let end = FORM + slide;
            let path = |form: [f32; 4], go: [f32; 4], last: f32| Path { pieces: vec![(0.0, form), (FORM, go)], end, last };
            let squeeze = path(ease_out(1.0, w0, FORM), shift(width, u0, du), bw.min(w) / w);
            let middle = path(ease_out(cx0, m0, FORM), shift(mid, u0, du), bc);
            let ahead = path([start, 0.0, 0.0, 0.0], [start, speed, 0.0, 0.0], bv - size / 2.0);
            // Back in the window's own directions: the top left of the strip.
            let corner = map(&middle, 1.0, -w / 2.0);
            let lead = if back { map(&ahead, -1.0, -size) } else { ahead };
            let fade_from = FORM + slide * 0.85;
            let clear = Path { pieces: vec![(0.0, [1.0, 0.0, 0.0, 0.0]), (fade_from, [1.0, -1.0 / (slide * 0.15), 0.0, 0.0])], end, last: 0.0 };
            let off = if back { h - f1 } else { f0 };
            let (source, x, y) = if columns { (Area { x: off, y: 0.0, w: size, h: w }, lead, corner) } else { (Area { x: 0.0, y: off, w, h: size }, corner, lead) };
            Strip { source, x, y, squeeze, clear }
        })
        .collect();
    Plan { columns, strips }
}

fn poly(p: [f32; 4], u: f32) -> f32 {
    p[0] + p[1] * u + p[2] * u * u + p[3] * u * u * u
}

/// `a` to `b` over `len` seconds, slowing down.
fn ease_out(a: f32, b: f32, len: f32) -> [f32; 4] {
    [a, 2.0 * (b - a) / len, -(b - a) / (len * len), 0.0]
}

/// `p(a + b t)` as a polynomial in `t`.
fn shift(p: [f32; 4], a: f32, b: f32) -> [f32; 4] {
    const BINOM: [[f32; 4]; 4] = [[1., 0., 0., 0.], [1., 1., 0., 0.], [1., 2., 1., 0.], [1., 3., 3., 1.]];
    let mut out = [0f32; 4];
    for (k, c) in p.iter().enumerate() {
        for j in 0..=k {
            out[j] += c * BINOM[k][j] * a.powi((k - j) as i32) * b.powi(j as i32);
        }
    }
    out
}

/// `k p + c`, piece by piece.
fn map(p: &Path, k: f32, c: f32) -> Path {
    Path { pieces: p.pieces.iter().map(|(s, q)| (*s, [k * q[0] + c, k * q[1], k * q[2], k * q[3]])).collect(), end: p.end, last: k * p.last + c }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIN: Area = Area { x: 300.0, y: 120.0, w: 900.0, h: 600.0 };

    /// The bar on each edge of a 1920 × 1080 screen, with the button near its middle.
    fn cases() -> [(Area, bool, bool); 4] {
        [
            (Area { x: 940.0, y: 1040.0, w: 40.0, h: 40.0 }, false, false),
            (Area { x: 1400.0, y: 0.0, w: 40.0, h: 40.0 }, true, false),
            (Area { x: 0.0, y: 600.0, w: 40.0, h: 40.0 }, true, true),
            (Area { x: 1880.0, y: 200.0, w: 40.0, h: 40.0 }, false, true),
        ]
    }

    #[test]
    fn strips_cover_the_window_once() {
        for (to, back, columns) in cases() {
            let p = plan(WIN, to, back, columns);
            assert!((12..=40).contains(&p.strips.len()));
            let mut spans: Vec<(f32, f32)> = p.strips.iter().map(|s| if columns { (s.source.x, s.source.w) } else { (s.source.y, s.source.h) }).collect();
            spans.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut at = 0.0;
            for (o, len) in spans {
                assert_eq!(o, at, "joined, no gaps or overlaps");
                at += len;
            }
            assert_eq!(at, if columns { WIN.w } else { WIN.h });
        }
    }

    #[test]
    fn it_starts_where_the_window_is_and_ends_in_the_button() {
        for (to, back, columns) in cases() {
            for s in plan(WIN, to, back, columns).strips {
                // At the start every strip shows its own part of the window in place.
                assert!((s.x.at(0.0) - (WIN.x + s.source.x)).abs() < 0.01, "{back} {columns}");
                assert!((s.y.at(0.0) - (WIN.y + s.source.y)).abs() < 0.01, "{back} {columns}");
                assert_eq!((s.squeeze.at(0.0), s.clear.at(0.0)), (1.0, 1.0));
                // At the end its middle is in the button, it is as wide as the button and gone.
                let t = s.x.end;
                let (mx, my) = (s.x.at(t) + s.source.w / 2.0, s.y.at(t) + s.source.h / 2.0);
                assert!((mx - (to.x + to.w / 2.0)).abs() < 0.5 && (my - (to.y + to.h / 2.0)).abs() < 0.5, "{back} {columns}: {mx} {my}");
                assert!((s.squeeze.at(t) * if columns { WIN.h } else { WIN.w } - to.w * 0.9).abs() < 0.5);
                assert_eq!(s.clear.at(t), 0.0);
                assert!(t <= FORM + SLIDE + 0.03);
            }
        }
    }

    #[test]
    fn nothing_jumps_between_the_two_phases() {
        for (to, back, columns) in cases() {
            for s in plan(WIN, to, back, columns).strips {
                for p in [&s.x, &s.y, &s.squeeze] {
                    let (before, after) = (p.at(FORM - 1e-6), p.at(FORM + 1e-6));
                    assert!((before - after).abs() < 0.5, "{back} {columns}: {before} {after}");
                    let near_end = p.at(p.end - 1e-4);
                    assert!((near_end - p.last).abs() < 1.0, "lands where it ends: {near_end} {}", p.last);
                }
            }
        }
    }

    #[test]
    fn the_side_nearest_the_bar_goes_in_first_and_the_strips_stay_joined() {
        let p = plan(WIN, cases()[0].0, false, false);
        let ends: Vec<f32> = p.strips.iter().map(|s| s.y.end).collect();
        assert!(ends.windows(2).all(|e| e[0] >= e[1]), "the bottom strip ends first");
        // Halfway down the slide, each strip still starts where the one above it ends.
        let t = FORM + 0.1;
        for w in p.strips.windows(2) {
            assert!((w[0].y.at(t) + w[0].source.h - w[1].y.at(t)).abs() < 0.5);
        }
    }

    #[test]
    fn too_small_to_pour() {
        assert!(plan(Area { w: 1.0, ..WIN }, cases()[0].0, false, false).strips.is_empty());
    }
}
