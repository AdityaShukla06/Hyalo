//! Alt+Tab: live pictures of every window, numbered, filtered by typing. Laid out as a grid, or as a ring, a fan or
//! a pile (flip) where the pictures turn in perspective and travel on a spring when another window is chosen.
use crate::state::*;
use crate::ui::*;
use smooth_core::config::SwitchStyle;
use smooth_core::i18n::tr;
use smooth_core::switcher::{lay, LENS};
use smooth_core::{rect, Rect};

const PAD: f32 = 16.0;
const HEAD: f32 = 32.0;

/// Columns and tile size for `n` windows on this screen.
fn grid(n: usize, ctx: Ctx) -> (usize, f32, f32) {
    let n = n.max(1);
    let room = (ctx.w * 0.86 - 2.0 * PAD, ctx.h * 0.74 - 2.0 * PAD);
    let tile = |cols: usize| (room.0 / cols as f32).min(330.0).min((room.1 / n.div_ceil(cols) as f32 - HEAD) * 1.6);
    // As big as possible while everything fits. Several ways to do that: rather wide than tall, and full rows.
    let most = (1..=n.min(9)).map(tile).fold(0.0, f32::max);
    let shape = |cols: usize| {
        let rows = n.div_ceil(cols);
        let wide = cols as f32 * most / (rows as f32 * (most / 1.6 + HEAD));
        (wide / 2.2).ln().abs() + 0.3 * (cols * rows - n) as f32
    };
    let cols = (1..=n.min(9)).filter(|c| tile(*c) > most - 0.5).min_by(|a, b| shape(*a).total_cmp(&shape(*b))).unwrap_or(1);
    (cols, most, most / 1.6 + HEAD)
}

/// Room below the cards for the chosen window's name, in the styles that are not a grid.
const NAME: f32 = 56.0;

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let n = st.switch.len();
    let filter = if st.draft(Field::Filter).is_empty() { 0.0 } else { 40.0 };
    if n == 0 {
        return (380.0, 130.0 + filter);
    }
    if st.cfg.general.alt_tab_style != SwitchStyle::Grid {
        return ((ctx.w * 0.92).min(1700.0), (ctx.h * 0.78).min(980.0));
    }
    let (cols, w, h) = grid(n, ctx);
    ((cols as f32 * w + 2.0 * PAD).max(260.0), n.div_ceil(cols) as f32 * h + 2.0 * PAD + filter)
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    if !st.draft(Field::Filter).is_empty() {
        let mut f = a.cut_top(34.0);
        a.cut_top(6.0);
        ui.p.icon(g::SEARCH, f.cut_left(28.0), 14.0, c.dim);
        ui.edit(f, Field::Filter, "", 14.0);
    }
    if st.switch.is_empty() {
        return ui.empty(a, g::WINDOW, tr("No windows"), if st.draft(Field::Filter).is_empty() { "" } else { tr("Nothing matches") });
    }
    let style = st.cfg.general.alt_tab_style;
    if style != SwitchStyle::Grid {
        return cards(ui, style, a);
    }
    let (cols, w, h) = grid(st.switch.len(), ui.ctx);
    let left = a.cx() - cols as f32 * w / 2.0;
    for (i, hwnd) in st.switch.iter().enumerate() {
        let Some(win) = st.wins.iter().find(|x| x.hwnd == *hwnd) else { continue };
        let id = st.owner.get(hwnd).cloned().unwrap_or_default();
        let r = rect(left + (i % cols) as f32 * w, a.y + (i / cols) as f32 * h, w, h).inset(4.0, 4.0);
        let on = i == st.selected;
        if on {
            ui.out.ring = Some((r, 16.0));
        }
        let s = ui.spot(r, &st.window_name(win), 16.0, Act::Window(*hwnd));
        s.role = Role::Radio(on);
        s.glow = None;
        let mut t = rect(r.x + 10.0, r.y + 5.0, r.w - 14.0, 22.0);
        ui.picture(&IconRef::App(id.clone()), t.cut_left(18.0).center(17.0, 17.0));
        t.cut_left(7.0);
        if i < 9 {
            ui.center(&(i + 1).to_string(), t.cut_right(18.0), 11.0, 600, c.faint);
        }
        ui.text(&win.title, t, 12.0, if on { 600 } else { 400 }, if on { c.text } else { c.dim });
        let shot = rect(r.x + 7.0, r.y + 30.0, r.w - 14.0, r.h - 37.0);
        ui.p.fill(shot, 11.0, c.card);
        if win.minimized {
            ui.picture(&IconRef::App(id), shot.center(48.0, 48.0));
        } else {
            ui.out.thumbs.push(Thumb { source: *hwnd, at: shot, tilt: Tilt::FLAT });
        }
    }
}

/// Ring, fan or flip: the pictures are the cards, the chosen window's name below them.
fn cards(ui: &mut Ui, style: SwitchStyle, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut name = a.cut_bottom(NAME);
    let n = st.switch.len();
    ui.out.glide = true;
    for card in lay(style, n, st.selected, (a.x, a.y, a.w, a.h)) {
        let hwnd = st.switch[card.index];
        let Some(win) = st.wins.iter().find(|x| x.hwnd == hwnd) else { continue };
        let at = rect(card.x - card.w / 2.0, card.y - card.h / 2.0, card.w, card.h);
        if card.fade > 0.0 {
            let (x, y, w, h) = card.bounds();
            let s = ui.spot(rect(x, y, w, h), &st.window_name(win), 12.0, Act::Window(hwnd));
            s.role = Role::Radio(card.index == st.selected);
            s.glow = None;
        }
        let tilt = Tilt { turn: card.turn, lean: card.tilt, lens: LENS * card.w, fade: card.fade };
        if win.minimized {
            // No live picture of a minimised window: a card standing like the others with its icon, drawn under the
            // live pictures.
            if card.fade > 0.0 {
                let id = st.owner.get(&hwnd).cloned().unwrap_or_default();
                let q = smooth_compose::thumbs::corners(at.center(at.w * 0.9, at.h * 0.9), tilt, (at.w, at.h));
                let f = card.fade;
                ui.p.quad(q, &[(0.0, c.card.alpha(c.card.a * f)), (1.0, c.card.alpha(c.card.a * f * 0.8))], c.line.alpha(c.line.a * f));
                let (mx, my) = (q.iter().map(|p| p.0).sum::<f32>() / 4.0, q.iter().map(|p| p.1).sum::<f32>() / 4.0);
                let s = (at.h * 0.32).min(64.0);
                ui.picture(&IconRef::App(id), rect(mx - s / 2.0, my - s / 2.0, s, s));
            }
        } else {
            ui.out.thumbs.push(Thumb { source: hwnd, at, tilt });
        }
    }
    let Some(hwnd) = st.switch.get(st.selected) else { return };
    let Some(win) = st.wins.iter().find(|x| x.hwnd == *hwnd) else { return };
    let id = st.owner.get(hwnd).cloned().unwrap_or_default();
    let count = format!("{} / {n}", st.selected + 1);
    let cw = ui.p.measure(&count, 12.0, 500) + 8.0;
    let tw = (ui.p.measure(&win.title, 15.0, 600) + 34.0).min(name.w - cw - 40.0);
    let mut row = name.cut_top(NAME).center(tw + cw + 14.0, 28.0);
    ui.picture(&IconRef::App(id), row.cut_left(22.0).center(20.0, 20.0));
    row.cut_left(10.0);
    ui.text(&win.title, row.cut_left(tw - 32.0), 15.0, 600, c.text);
    row.cut_left(14.0);
    ui.text(&count, row, 12.0, 500, c.faint);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn any_number_of_windows_fits_the_screen() {
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (1080.0, 1920.0), (2560.0, 1440.0)] {
            let ctx = Ctx { apps: 0, monitor: 0, w, h };
            for n in 1..60 {
                let (cols, tw, th) = grid(n, ctx);
                assert!(cols as f32 * tw + 2.0 * PAD <= w && n.div_ceil(cols) as f32 * th + 2.0 * PAD <= h * 0.8, "{n} on {w}x{h}");
                assert!(tw > 40.0, "{n} on {w}x{h}: {tw}");
            }
        }
    }

    #[test]
    fn wide_rather_than_tall() {
        let ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
        let cols = |n| grid(n, ctx).0;
        assert_eq!((cols(1), cols(2), cols(3), cols(4)), (1, 2, 3, 2));
        assert_eq!((cols(5), cols(6), cols(7), cols(8), cols(9)), (3, 3, 4, 4, 3));
    }
}
