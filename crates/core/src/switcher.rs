//! Where the window switcher puts its cards in the ring, fan and flip styles. The grid lays itself out in its view.
//!
//! A card is a box for one window's picture: its middle, its size, how far it is turned round the upright axis
//! (`turn`, seen in perspective), how far it leans in the plane of the screen (`tilt`), and how clear it is. Cards come
//! back to front, so the chosen window is always the last one and drawn on top.
use crate::config::SwitchStyle;

/// The distance of the eye from a card, in card widths. The compositor's perspective uses the same number.
pub const LENS: f32 = 1.6;
/// Cards are made for pictures of this shape; the picture is fitted inside.
const SHAPE: f32 = 1.6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    /// Which window, as an index into the list given.
    pub index: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Radians round the upright axis through the card's middle. Positive turns the right edge away.
    pub turn: f32,
    /// Radians in the plane of the screen, clockwise.
    pub tilt: f32,
    /// 0 hidden, 1 clear.
    pub fade: f32,
}

impl Card {
    /// The upright rectangle it covers on the screen, perspective included.
    pub fn bounds(&self) -> (f32, f32, f32, f32) {
        let (s, c) = (self.tilt.sin().abs(), self.tilt.cos().abs());
        // The near edge of a turned card comes closer and grows.
        let near = 1.0 / (1.0 - 0.5 * self.turn.sin().abs() / LENS);
        let (w, h) = (self.w * c + self.h * near * s, self.w * s + self.h * near * c);
        (self.x - w / 2.0, self.y - h / 2.0, w, h)
    }
}

/// Cards for `n` windows with `chosen` picked, inside the area `(x, y, w, h)`, back to front. Empty for the grid.
pub fn lay(style: SwitchStyle, n: usize, chosen: usize, area: (f32, f32, f32, f32)) -> Vec<Card> {
    if n == 0 || area.2 <= 0.0 || area.3 <= 0.0 {
        return vec![];
    }
    let chosen = chosen.min(n - 1);
    let mut cards = match style {
        SwitchStyle::Grid => return vec![],
        SwitchStyle::Ring => ring(n, chosen, area),
        SwitchStyle::Fan => fan(n, chosen, area),
        SwitchStyle::Flip => flip(n, chosen, area),
    };
    fit(&mut cards, area);
    cards
}

fn card(index: usize, x: f32, y: f32, w: f32) -> Card {
    Card { index, x, y, w, h: w / SHAPE, turn: 0.0, tilt: 0.0, fade: 1.0 }
}

/// Every window round an oval seen from the front and a little above; the chosen one at the front.
fn ring(n: usize, chosen: usize, (ax, ay, aw, ah): (f32, f32, f32, f32)) -> Vec<Card> {
    let crowd = (12.0 / n as f32).sqrt().clamp(0.6, 1.0);
    let bw = (aw * 0.34).min(ah * 0.5 * SHAPE).min(520.0) * crowd;
    let bh = bw / SHAPE;
    let (top, bottom) = (ay + bh * 0.25, ay + ah - bh / 2.0);
    let ry = ((bottom - top) / 2.0).min(bh * 0.55).max(0.0);
    let cy = (top + bottom) / 2.0;
    let rx = (aw / 2.0 - bw * 0.375).max(0.0);
    let cx = ax + aw / 2.0;
    let mut v: Vec<Card> = (0..n)
        .map(|i| {
            let a = std::f32::consts::TAU * (i as f32 - chosen as f32) / n as f32;
            let near = (1.0 + a.cos()) / 2.0;
            let mut c = card(i, cx + rx * a.sin(), cy + ry * a.cos(), bw * (0.5 + 0.5 * near));
            c.turn = a.sin() * 0.6;
            c.fade = 0.55 + 0.45 * near;
            c
        })
        .collect();
    // Back to front: the further round, the further back. Ties go to the left one first, so it never flickers.
    v.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    v
}

/// Cards held like a hand, leaning out from a point below; the chosen one lifted out of it.
fn fan(n: usize, chosen: usize, (ax, ay, aw, ah): (f32, f32, f32, f32)) -> Vec<Card> {
    let bw = (aw * 0.3).min(ah * 0.55 * SHAPE).min(460.0);
    let bh = bw / SHAPE;
    let lift = bh * 0.18;
    // The cards' middles sit on a circle round the point below.
    let rc = bh * 2.1;
    let room = ((aw / 2.0 - bw / 2.0) / rc).clamp(0.0, 1.0).asin() * 2.0;
    let spread = if n > 1 { (0.2 * (n - 1) as f32).min(1.75).min(room) } else { 0.0 };
    let step = if n > 1 { spread / (n - 1) as f32 } else { 0.0 };
    let (px, py) = (ax + aw / 2.0, ay + bh / 2.0 + lift + rc);
    let mut v: Vec<Card> = (0..n)
        .map(|i| {
            let a = (i as f32 - (n - 1) as f32 / 2.0) * step;
            let r = rc + if i == chosen { lift } else { 0.0 };
            let mut c = card(i, px + r * a.sin(), py - r * a.cos(), bw);
            c.tilt = a;
            c
        })
        .collect();
    // Left to right, as a hand is held, with the chosen one on top.
    let top = v.remove(chosen);
    v.push(top);
    v
}

/// How many cards of the pile can be seen.
const SEEN: usize = 10;

/// A pile going back into the screen, every card turned the same way; the chosen one at the front.
fn flip(n: usize, chosen: usize, (ax, ay, aw, ah): (f32, f32, f32, f32)) -> Vec<Card> {
    let bw = (aw * 0.42).min(ah * 0.62 * SHAPE).min(640.0);
    let (dx, dy) = (aw * 0.045, ah * 0.045);
    let (x0, y0) = (ax + aw * 0.4, ay + ah * 0.6);
    let mut v: Vec<Card> = (0..n)
        .map(|k| {
            // Those out of sight wait at the back of the pile, so one going round never flies past it.
            let p = k.min(SEEN);
            let s = 0.93f32.powi(p as i32);
            let mut c = card((chosen + k) % n, x0 + dx * p as f32, y0 - dy * p as f32, bw * s);
            c.turn = 0.55;
            // Only the first few are worth seeing; the rest wait out of sight until they come forward.
            c.fade = (1.0 - (k as f32 - 6.0) / 4.0).clamp(0.0, 1.0);
            c
        })
        .collect();
    v.reverse();
    v
}

/// Shrink the whole arrangement round its middle if it does not fit, then put it in the middle of the area.
fn fit(cards: &mut [Card], (ax, ay, aw, ah): (f32, f32, f32, f32)) {
    let seen = || cards.iter().filter(|c| c.fade > 0.0).map(|c| c.bounds());
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (x, y, w, h) in seen() {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + w), y1.max(y + h));
    }
    if x0 > x1 {
        return;
    }
    let k = (aw / (x1 - x0)).min(ah / (y1 - y0)).min(1.0);
    let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (tx, ty) = (ax + aw / 2.0, ay + ah / 2.0);
    for c in cards {
        c.x = tx + (c.x - mx) * k;
        c.y = ty + (c.y - my) * k;
        c.w *= k;
        c.h *= k;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SwitchStyle::*;

    const AREAS: [(f32, f32, f32, f32); 3] = [(0.0, 0.0, 1600.0, 800.0), (40.0, 30.0, 900.0, 1500.0), (0.0, 0.0, 1100.0, 560.0)];

    fn each(mut f: impl FnMut(SwitchStyle, usize, usize, (f32, f32, f32, f32), Vec<Card>)) {
        for style in [Ring, Fan, Flip] {
            for n in [1, 2, 5, 30] {
                for chosen in [0, n / 2, n - 1] {
                    for area in AREAS {
                        f(style, n, chosen, area, lay(style, n, chosen, area));
                    }
                }
            }
        }
    }

    #[test]
    fn every_window_has_one_card() {
        each(|style, n, chosen, _, v| {
            let mut seen: Vec<usize> = v.iter().map(|c| c.index).collect();
            seen.sort();
            assert_eq!(seen, (0..n).collect::<Vec<_>>(), "{style:?} {n} {chosen}");
        });
    }

    #[test]
    fn cards_fit_the_area() {
        each(|style, n, chosen, (ax, ay, aw, ah), v| {
            for c in v.iter().filter(|c| c.fade > 0.0) {
                let (x, y, w, h) = c.bounds();
                assert!([c.x, c.y, c.w, c.h, c.turn, c.tilt, c.fade].iter().all(|f| f.is_finite()), "{style:?} {n}");
                assert!(x >= ax - 0.5 && y >= ay - 0.5 && x + w <= ax + aw + 0.5 && y + h <= ay + ah + 0.5, "{style:?} {n} {chosen} {c:?} in {aw}x{ah}");
                assert!(c.w > 40.0, "{style:?} {n}: {}", c.w);
            }
        });
    }

    #[test]
    fn the_chosen_one_is_in_front_clear_and_biggest() {
        each(|style, n, chosen, _, v| {
            let front = v.last().unwrap();
            assert_eq!(front.index, chosen, "{style:?} {n}");
            assert_eq!(front.fade, 1.0);
            assert!(v.iter().all(|c| c.w <= front.w + 0.01), "{style:?} {n}");
        });
    }

    #[test]
    fn ring_turns_round_the_chosen_one() {
        let area = AREAS[0];
        let v = lay(Ring, 5, 0, area);
        let at = |i: usize| *v.iter().find(|c| c.index == i).unwrap();
        // Mirror images on both sides of the front card.
        let mid = area.0 + area.2 / 2.0;
        assert!((at(1).x - mid + (at(4).x - mid)).abs() < 0.5 && (at(1).y - at(4).y).abs() < 0.5);
        assert!(at(1).x > mid && at(1).turn > 0.0, "the next one is on the right, turned away");
        // Choosing the next window moves every card one place round.
        let w = lay(Ring, 5, 1, area);
        let after = |i: usize| *w.iter().find(|c| c.index == i).unwrap();
        for i in 0..5 {
            let (a, b) = (at(i), after((i + 1) % 5));
            assert!((a.x - b.x).abs() < 0.5 && (a.y - b.y).abs() < 0.5 && (a.w - b.w).abs() < 0.5, "{i}");
        }
    }

    #[test]
    fn fan_leans_from_left_to_right_and_lifts_the_chosen_one() {
        let v = lay(Fan, 5, 2, AREAS[0]);
        let at = |i: usize| *v.iter().find(|c| c.index == i).unwrap();
        for i in 1..5 {
            assert!(at(i).tilt > at(i - 1).tilt && at(i).x > at(i - 1).x, "{i}");
        }
        assert!(at(2).tilt.abs() < 1e-4, "the middle one stands upright");
        let rest = lay(Fan, 5, 0, AREAS[0]);
        let still = rest.iter().find(|c| c.index == 2).unwrap();
        assert!(at(2).y < still.y - 5.0, "lifted out of the hand");
        // Thirty cards still spread no wider than about a hundred degrees.
        let many = lay(Fan, 30, 0, AREAS[0]);
        let (lo, hi) = many.iter().fold((0f32, 0f32), |(a, b), c| (a.min(c.tilt), b.max(c.tilt)));
        assert!(hi - lo <= 1.75 + 1e-4 && hi > 0.5);
    }

    #[test]
    fn flip_piles_the_next_windows_behind() {
        let v = lay(Flip, 30, 3, AREAS[0]);
        let order: Vec<usize> = v.iter().rev().map(|c| c.index).take(4).collect();
        assert_eq!(order, [3, 4, 5, 6], "front to back in switching order");
        assert!(v.windows(2).all(|p| p[0].w <= p[1].w && p[0].x >= p[1].x), "smaller and further up the pile");
        let (x0, y0, x1, y1) = v.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |a, c| {
            let (x, y, w, h) = c.bounds();
            (a.0.min(x), a.1.min(y), a.2.max(x + w), a.3.max(y + h))
        });
        assert!(x0 >= 0.0 && y0 >= 0.0 && x1 <= AREAS[0].2 + 0.5 && y1 <= AREAS[0].3 + 0.5, "the hidden ones wait inside too");
        assert_eq!(v.iter().filter(|c| c.fade > 0.0).count(), 10, "only the first ten are seen");
        let two = lay(Flip, 2, 1, AREAS[0]);
        assert_eq!((two[0].index, two[1].index), (0, 1));
    }

    #[test]
    fn nothing_to_lay_out() {
        assert!(lay(Ring, 0, 0, AREAS[0]).is_empty());
        assert!(lay(Grid, 5, 0, AREAS[0]).is_empty());
        assert!(lay(Fan, 3, 0, (0.0, 0.0, 0.0, 400.0)).is_empty());
        assert_eq!(lay(Flip, 3, 9, AREAS[0]).last().unwrap().index, 2, "a chosen index past the end is the last");
    }
}
