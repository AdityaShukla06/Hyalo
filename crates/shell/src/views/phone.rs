//! The panel with the code for the phone (P8): the QR code and its address, what is going on, and plain
//! words about how safe it is. It grows out of the island; closing it stops the server.
use crate::state::*;
use crate::ui::*;
use smooth_core::color::{rgb, Color};
use smooth_core::i18n::tr;
use smooth_core::rect;

const W: f32 = 420.0;
const PAD: f32 = 18.0;
const HEAD: f32 = 40.0;
/// The white square the code stands on, quiet zone included.
const CODE: f32 = 236.0;
const ROW: f32 = 44.0;

/// Words about safety, shown wherever the code is.
pub const SAFETY: &str = "Only a phone on this Wi-Fi that scans this code gets in, and only the first one, unless you allow another. The connection is not encrypted: others on the same Wi-Fi could see what is sent. Closing this panel stops it.";
const FIREWALL: &str = "Windows may now ask whether Hyalo may use the network. Allow it on private networks only. Hyalo changes no firewall rules by itself, and nothing listens until you go on.";

fn text_h(ui_w: f32, sh: &smooth_compose::painter::Shared, s: &str, size: f32) -> f32 {
    sh.measure(s, size, 400, Some(ui_w)).1
}

pub fn size(st: &State, sh: &smooth_compose::painter::Shared, ctx: Ctx) -> (f32, f32) {
    let p = &st.phone;
    let inner = W - 2.0 * PAD;
    let mut h = PAD + HEAD + 8.0;
    if let Some(pr) = &p.problem {
        h += 30.0 + text_h(inner, sh, &problem_text(pr).1, 13.0) + 14.0 + 40.0;
    } else if p.first {
        h += text_h(inner, sh, tr(FIREWALL), 13.0) + 14.0 + 40.0;
    } else {
        h += CODE + 10.0 + 20.0 + 10.0 + text_h(inner, sh, tr(SAFETY), 12.0) + 12.0;
        h += (p.knocks.len() + p.asks.len() + p.jobs.len()) as f32 * ROW;
        h += p.received.len().min(3) as f32 * 24.0;
    }
    (W.min(ctx.w - 24.0), (h + PAD).min(ctx.h - 24.0))
}

/// The title and the words for a problem.
fn problem_text(p: &PhoneProblem) -> (String, String) {
    match p {
        PhoneProblem::Off => (tr("Sending to the phone is off").into(), tr("Switch it on in the settings, under Panels.").into()),
        PhoneProblem::Offline => (tr("Not connected to a network").into(), tr("Connect this PC to your Wi-Fi, then try again.").into()),
        PhoneProblem::Public(name) => (
            tr("“{}” is a public network").replace("{}", name),
            tr("Windows treats this network as public, so Hyalo opens nothing on it. If it is your own Wi-Fi, open Settings › Network & internet › Wi-Fi, choose the network and set it to Private network. Then try again.").into(),
        ),
        PhoneProblem::Idle => (tr("Stopped after five minutes without use").into(), tr("Nothing listens now. Start again to get a new code.").into()),
        PhoneProblem::Failed(why) => (tr("The code could not be made").into(), why.clone()),
    }
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let p = &st.phone;
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(HEAD);
    ui.icon_button(head.cut_right(36.0).center(34.0, 34.0), g::CLOSE, tr("Close and stop"), Act::Close);
    ui.p.icon(g::PHONE, head.cut_left(28.0), 18.0, c.accent);
    head.cut_left(6.0);
    ui.text(tr("Send to your phone"), head, 17.0, 600, c.text);
    a.cut_top(8.0);
    if let Some(pr) = &p.problem {
        let (title, words) = problem_text(pr);
        ui.text(&title, a.cut_top(24.0), 14.5, 600, c.text);
        a.cut_top(6.0);
        let h = ui.p.shared().measure(&words, 13.0, 400, Some(a.w)).1;
        ui.para(&words, a.cut_top(h), 13.0, c.dim);
        a.cut_top(14.0);
        let row = a.cut_top(36.0);
        match pr {
            PhoneProblem::Off => {
                ui.button(row, None, tr("Open settings"), Kind::Normal, Act::Open(What::Settings(Page::Panels)));
            }
            PhoneProblem::Public(_) => {
                let [l, r] = row.columns(2, 8.0)[..] else { return };
                ui.button(l, None, tr("Network settings"), Kind::Normal, Act::Url("ms-settings:network-status".into()));
                ui.button(r, None, tr("Try again"), Kind::Primary, Act::PhoneStart);
            }
            _ => {
                ui.button(row, None, tr("Start again"), Kind::Primary, Act::PhoneStart);
            }
        }
        return;
    }
    if p.first {
        let h = ui.p.shared().measure(tr(FIREWALL), 13.0, 400, Some(a.w)).1;
        ui.para(tr(FIREWALL), a.cut_top(h), 13.0, c.dim);
        a.cut_top(14.0);
        ui.button(a.cut_top(36.0), None, tr("Show the code"), Kind::Primary, Act::PhoneStart);
        return;
    }
    // The code: dark on white with a wide margin, whatever the surface around it.
    let square = a.cut_top(CODE).center(CODE, CODE);
    ui.p.fill(square, 16.0, Color::WHITE);
    if let Some(q) = &p.qr {
        let n = q.size as f32 + 8.0;
        let m = (CODE / n).floor().max(1.0);
        let side = m * n;
        let o = square.center(side, side);
        let ink = rgb(0x111114);
        for y in 0..q.size {
            let mut x = 0;
            while x < q.size {
                if !q.get(x, y) {
                    x += 1;
                    continue;
                }
                let start = x;
                while x < q.size && q.get(x, y) {
                    x += 1;
                }
                // Runs overlap a hair, so that no seam shows between modules.
                ui.p.fill(rect(o.x + (start as f32 + 4.0) * m, o.y + (y as f32 + 4.0) * m, (x - start) as f32 * m + 0.4, m + 0.4), 0.0, ink);
            }
        }
    }
    ui.spot(square, &format!("{}: {}", tr("QR code"), p.url.to_lowercase()), 16.0, Act::None);
    a.cut_top(10.0);
    ui.center(&p.url, a.cut_top(20.0), 12.5, 600, c.text);
    a.cut_top(10.0);
    let h = ui.p.shared().measure(tr(SAFETY), 12.0, 400, Some(a.w)).1;
    ui.para(tr(SAFETY), a.cut_top(h), 12.0, c.dim);
    a.cut_top(12.0);
    for t in &p.knocks {
        let mut r = a.cut_top(ROW).inset(0.0, 4.0);
        ui.card(r);
        let mut q = r.inset(10.0, 0.0);
        let no = q.cut_right(56.0).center(56.0, 28.0);
        q.cut_right(6.0);
        let yes = q.cut_right(70.0).center(70.0, 28.0);
        ui.button(no, None, tr("No"), Kind::Quiet, Act::PhoneLetIn(t.clone(), false));
        ui.button(yes, None, tr("Allow"), Kind::Primary, Act::PhoneLetIn(t.clone(), true));
        ui.text(tr("Another phone wants to use the code"), q, 13.0, 400, c.text);
        r.cut_top(0.0);
    }
    for t in &p.asks {
        let r = a.cut_top(ROW).inset(0.0, 4.0);
        ui.card(r);
        let mut q = r.inset(10.0, 0.0);
        let no = q.cut_right(56.0).center(56.0, 28.0);
        q.cut_right(6.0);
        let yes = q.cut_right(70.0).center(70.0, 28.0);
        ui.button(no, None, tr("No"), Kind::Quiet, Act::PhoneSend(t.clone(), false));
        ui.button(yes, None, tr("Allow"), Kind::Primary, Act::PhoneSend(t.clone(), true));
        ui.text(tr("The phone wants to send files"), q, 13.0, 400, c.text);
    }
    for (_, name, done, total, up) in &p.jobs {
        let mut r = a.cut_top(ROW).inset(0.0, 4.0);
        let k = if *total > 0 { (*done as f32 / *total as f32).clamp(0.0, 1.0) } else { 0.0 };
        let line = r.cut_bottom(6.0);
        ui.p.fill(line, 3.0, c.track);
        ui.p.fill(rect(line.x, line.y, line.w * k, line.h), 3.0, c.accent);
        let way = if *up { tr("From the phone") } else { tr("To the phone") };
        ui.text(&format!("{way}: {name}"), r.cut_left(r.w - 50.0), 12.5, 400, c.text);
        ui.right(&format!("{}%", (k * 100.0).round()), r, 12.5, 600, c.dim);
    }
    for name in p.received.iter().take(3) {
        let r = a.cut_top(24.0);
        ui.text(&format!("{} {name}", tr("Saved in Downloads › Hyalo:")), r, 12.0, 400, c.good);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_safety_words_say_what_is_true() {
        assert!(super::SAFETY.contains("not encrypted"));
        assert!(super::FIREWALL.contains("changes no firewall rules"));
    }
}
