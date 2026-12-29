//! The first start: how much it should do, whether it replaces the taskbar, and done.
use crate::state::*;
use crate::ui::*;
use smooth_core::config::Tier;
use smooth_core::i18n::tr;
use smooth_core::modes::{self, Why};
use smooth_core::{rect, Rect};
use std::rc::Rc;

pub const SIZE: (f32, f32) = (560.0, 470.0);

pub fn draw(ui: &mut Ui, step: u8) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(34.0, 30.0);
    let mut foot = a.cut_bottom(40.0);
    for i in 0..3u8 {
        let on = i == step;
        ui.p.fill(rect(foot.x + i as f32 * 14.0 + if i > step { 14.0 } else { 0.0 }, foot.cy() - 3.5, if on { 21.0 } else { 7.0 }, 7.0), 3.5, if on { c.accent } else { c.track });
    }
    let next = foot.cut_right(140.0);
    let back = |ui: &mut Ui, foot: &mut Rect, to: u8| {
        ui.button(foot.cut_right(110.0).inset(6.0, 0.0), None, tr("Back"), Kind::Quiet, Act::Open(What::Welcome(to)));
    };
    match step {
        0 => {
            let mut top = a.cut_top(44.0);
            mark(ui, top.cut_left(36.0).center(36.0, 36.0));
            top.cut_left(14.0);
            ui.text(&format!("{} {}", tr("This is"), smooth_core::APP), top, 24.0, 600, c.text);
            a.cut_top(8.0);
            let h = ui.para(tr("First, how much should it do? Each level sets many settings at once. You can change any of them later."), a, 13.5, c.dim);
            a.cut_top(h + 14.0);
            let (suggested, why) = modes::suggest(&st.pc);
            let why = match why {
                Why::Memory => format!("{:.0} GB", (st.pc.ram as f32 / (1u64 << 30) as f32).round()),
                Why::Graphics => tr("simple graphics").into(),
                Why::Battery => tr("runs on a battery").into(),
                Why::Strong => tr("strong graphics").into(),
                Why::Usual => String::new(),
            };
            for (t, title, sub) in [
                (Tier::Lite, tr("Lite"), tr("The bar, the island and the clock. The least memory and battery.")),
                (Tier::Balanced, tr("Balanced"), tr("Music, notifications, the clipboard and widgets. A good start for most PCs.")),
                (Tier::Full, tr("Full"), tr("Everything, including what costs more, such as live wallpapers.")),
            ] {
                let tag = (t == suggested && st.pc.ram != 0).then(|| if why.is_empty() { tr("Suggested for this PC").to_string() } else { format!("{} ({why})", tr("Suggested for this PC")) });
                choice(ui, &mut a, title, sub, tag.as_deref(), st.mine().general.tier == t, Act::Set(Rc::new(move |c| modes::choose(c, t))));
            }
            ui.button(next, None, tr("Continue"), Kind::Primary, Act::Open(What::Welcome(1)));
        }
        1 => {
            head(ui, &mut a, tr("Replace the taskbar?"), tr("Either way, quitting brings everything back as it was."));
            let on = st.mine().general.replace_taskbar;
            choice(
                ui,
                &mut a,
                tr("Replace it"),
                tr("The Windows taskbar hides while this runs. The Windows key and Alt+Tab open Start and the switcher from here."),
                None,
                on,
                Act::Set(Rc::new(|c| {
                    c.general.replace_taskbar = true;
                    (c.general.win_key, c.general.alt_tab) = (true, true);
                })),
            );
            choice(
                ui,
                &mut a,
                tr("Keep it"),
                tr("The bar sits beside the Windows taskbar. No keys are taken."),
                None,
                !on,
                Act::Set(Rc::new(|c| {
                    c.general.replace_taskbar = false;
                    (c.general.win_key, c.general.alt_tab) = (false, false);
                })),
            );
            back(ui, &mut foot, 0);
            ui.button(next, None, tr("Continue"), Kind::Primary, Act::Open(What::Welcome(2)));
        }
        _ => {
            head(ui, &mut a, tr("Ready"), tr("Here is where to find things."));
            for (gl, t) in [
                (g::SETTINGS, tr("Settings: right-click the bar, or start the app again")),
                (g::SEARCH, tr("Find a setting by typing what it does")),
                (g::RESTART, tr("Quit at any time and your taskbar comes back")),
            ] {
                let mut r = a.cut_top(32.0);
                ui.p.icon(gl, r.cut_left(20.0), 15.0, c.accent);
                r.cut_left(12.0);
                ui.text(t, r, 13.5, 400, c.text);
            }
            a.cut_top(12.0);
            let r = a.cut_top(64.0).inset(0.0, 4.0);
            ui.card(r);
            let q = r.inset(16.0, 0.0);
            let t = tr("Start with Windows");
            ui.text(t, rect(q.x, q.y + 9.0, q.w - 60.0, 20.0), 13.5, 600, c.text);
            ui.text(tr("Be there right after signing in"), rect(q.x, q.y + 29.0, q.w - 60.0, 18.0), 12.0, 400, c.dim);
            ui.toggle(r, 16.0, 16.0, st.autostart, t, Act::Autostart(!st.autostart));
            back(ui, &mut foot, 1);
            ui.button(next, None, tr("Start"), Kind::Primary, Act::Close);
        }
    }
}
/// A card to choose, with a ring when chosen.
fn choice(ui: &mut Ui, a: &mut Rect, title: &str, sub: &str, tag: Option<&str>, on: bool, act: Act) {
    let c = ui.c;
    let w = a.w - 32.0;
    let h = ui.p.shared().measure(sub, 12.0, 400, Some(w)).1.max(16.0);
    let r = a.cut_top(36.0 + h + 18.0).inset(0.0, 4.0);
    ui.card(r);
    if on {
        ui.p.stroke(r, 12.0, 2.0, c.accent);
    }
    ui.spot(r, title, 12.0, act).role = Role::Radio(on);
    let mut q = r.inset(16.0, 10.0);
    let mut line = q.cut_top(22.0);
    let tw = ui.p.shared().measure(title, 14.0, 600, None).0;
    ui.text(title, line.cut_left(tw + 10.0), 14.0, 600, c.text);
    if let Some(t) = tag {
        let w = ui.p.shared().measure(t, 11.0, 600, None).0 + 16.0;
        let chip = line.cut_left(w).center(w, 20.0);
        ui.p.fill(chip, 10.0, c.accent.alpha(0.18));
        ui.center(t, chip, 11.0, 600, c.accent);
    }
    q.cut_top(2.0);
    ui.para(sub, q, 12.0, c.dim);
}
fn head(ui: &mut Ui, a: &mut Rect, title: &str, sub: &str) {
    ui.text(title, a.cut_top(36.0), 24.0, 600, ui.c.text);
    ui.text(sub, a.cut_top(24.0), 13.5, 400, ui.c.dim);
    a.cut_top(18.0);
}
/// The mark of the app: four drops around a point.
pub fn mark(ui: &Ui, r: Rect) {
    let c = ui.c;
    let (s, gap) = (r.w * 0.46, r.w * 0.08);
    for (i, col) in [c.accent, c.accent.mix(c.text, 0.55), c.accent.mix(c.text, 0.55), c.accent].into_iter().enumerate() {
        ui.p.fill(rect(r.x + (i % 2) as f32 * (s + gap), r.y + (i / 2) as f32 * (s + gap), s, s), s * 0.38, col);
    }
}
