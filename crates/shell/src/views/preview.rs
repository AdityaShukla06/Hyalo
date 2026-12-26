//! The island at the top of some settings pages, drawn by the same code as the real one, with a
//! made-up song and a cover of our own. Its buttons play with that song and touch nothing real.
use super::{body, draw as view, radius, size};
use crate::state::*;
use crate::ui::*;
use smooth_compose::Bitmap;
use smooth_core::config::Island;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_platform as os;
use smooth_platform::image::Pixels;
use std::sync::Arc;
use std::time::Instant;

/// Space around the island.
const AROUND: f32 = 18.0;
/// The row of buttons above it.
const TOP: f32 = 40.0;

/// Whether page `p` shows the preview.
pub fn shows(st: &State, p: Page) -> bool {
    matches!(p, Page::Accessibility | Page::Look | Page::Island) && smooth_core::features::effective(&st.cfg, "general.preview")
}

fn what(st: &State) -> What {
    if st.preview.open {
        What::Home
    } else {
        What::Island(Island::Pill)
    }
}

/// How tall the card is.
pub fn height(st: &State, sh: &smooth_compose::painter::Shared, w: f32) -> f32 {
    let demo = demo(st);
    let (_, h) = size(&demo, sh, ctx(w), &what(st));
    TOP + h + 2.0 * AROUND
}

fn ctx(w: f32) -> Ctx {
    Ctx { apps: 0, monitor: 0, w, h: 900.0 }
}

/// A cover nobody else has: soft light on the accent.
fn cover(st: &State) -> Arc<Pixels> {
    let a = st.pal.accent;
    let (r, g, b) = (a.r * 255.0, a.g * 255.0, a.b * 255.0);
    let shift = st.preview.song as f32 * 23.0;
    let mut px = Vec::with_capacity(96 * 96 * 4);
    for y in 0..96u32 {
        for x in 0..96u32 {
            let d = ((x as f32 - 30.0 - shift).hypot(y as f32 - 34.0) / 70.0).min(1.0);
            let k = 1.0 - 0.6 * d;
            px.extend_from_slice(&[(b * k) as u8, (g * k) as u8, (r * k + 40.0 * (1.0 - d)).min(255.0) as u8, 255]);
        }
    }
    Arc::new(Pixels { w: 96, h: 96, bgra: px })
}

/// The settings as they are, with music playing.
fn demo(st: &State) -> State {
    let mut d = State::new(st.cfg.clone(), st.look);
    (d.pal, d.pals, d.accent, d.now, d.day) = (st.pal, st.pals, st.accent, st.now, st.day);
    let p = &st.preview;
    let (title, artist, duration) = SONGS[p.song % SONGS.len()];
    let pic = cover(st);
    d.cover = Some((pic.clone(), Bitmap::new(96, 96, pic.bgra.clone()), smooth_core::color::accent(&pic.rgba())));
    d.track = Some(os::media::Track {
        app: String::new(),
        title: title.into(),
        artist: artist.into(),
        album: String::new(),
        video: false,
        genres: vec![],
        cover: Some(pic),
        playing: p.playing,
        position: p.now(),
        duration,
        rate: 1.0,
        at: Instant::now(),
        can_next: true,
        can_prev: true,
        can_seek: true,
        sources: 1,
    });
    d
}

/// Its own buttons do the preview's things; the rest of the island is only to look at.
fn tame(a: &Act) -> Option<Act> {
    use os::media::Cmd;
    Some(match a {
        Act::Media(Cmd::Toggle) => Act::Preview(Pv::Play),
        Act::Media(Cmd::Next) => Act::Preview(Pv::Next),
        Act::Media(Cmd::Prev) => Act::Preview(Pv::Prev),
        Act::Slide(Slide::Seek) => Act::Slide(Slide::Preview),
        Act::Toggle(What::Home) | Act::Open(What::Home) => Act::Preview(Pv::Open(true)),
        Act::Close => Act::Preview(Pv::Open(false)),
        _ => return None,
    })
}

/// Draw the card into `r`, as tall as `height` says.
pub fn draw(ui: &mut Ui, r: Rect) {
    let st = ui.st;
    let c = ui.c;
    ui.card(r);
    let mut a = r.inset(16.0, 0.0);
    let mut top = a.cut_top(TOP);
    let open = st.preview.open;
    let seg = top.cut_right(220.0).center(220.0, 30.0);
    ui.segments(seg, &[(tr("Resting").into(), !open, Act::Preview(Pv::Open(false))), (tr("Open").into(), open, Act::Preview(Pv::Open(true)))]);
    ui.text(tr("Preview"), top, 13.5, 600, c.text);
    let demo = demo(st);
    let w = what(st);
    let sh = ui.p.shared();
    let (iw, ih) = size(&demo, sh, ctx(a.w), &w);
    let iw = iw.min(a.w);
    let at = rect(a.x + (a.w - iw) / 2.0, a.y + AROUND, iw, ih);
    // The glass, as the compositor would show it.
    let round = radius(st, &w, ih);
    // The surface over a band of colour, so see-through ones show what they do.
    let pal = st.pal_for(&w);
    let behind = rect(at.x - 18.0, at.y - 10.0, at.w + 36.0, at.h + 20.0);
    ui.p.fill_gradient(behind, 14.0, &[(0.0, smooth_core::color::rgb(0x2b5876)), (0.5, smooth_core::color::rgb(0xe6e6f0)), (1.0, smooth_core::color::rgb(0x8e3b5f))], true);
    let s = st.cfg.look.surface_of(crate::state::part(&w));
    let fill = if s.see_through() { pal.tint.0.alpha(pal.tint.0.a.max(0.9)) } else { pal.solid };
    ui.p.fill(at, round, fill);
    ui.p.stroke(at, round, 1.0, pal.rim.alpha(pal.rim.a.max(0.3)));
    let mut spots = vec![];
    ui.p.inner(at, |p| {
        let mut inside = Ui::new(p, &demo, ctx(iw));
        inside.c = pal;
        view(&mut inside, &w);
        if let Some((b, _)) = inside.out.body {
            let mut rest = Out::default();
            inside.p.clip(b);
            inside.p.inner(b, |q| {
                let mut list = Ui::new(q, &demo, ctx(b.w));
                list.c = pal;
                body(&mut list, &w);
                rest = std::mem::take(&mut list.out);
            });
            inside.p.unclip();
            spots.extend(rest.spots.into_iter().map(|mut s| {
                s.r = s.r.offset(b.x, b.y);
                s
            }));
        }
        spots.extend(std::mem::take(&mut inside.out.spots));
    });
    for mut s in spots {
        let Some(act) = tame(&s.act) else { continue };
        s.r = s.r.offset(at.x, at.y);
        s.act = act;
        s.alt = Act::None;
        (s.tip, s.drag, s.take, s.pic) = (None, None, None, None);
        ui.out.spots.push(s);
    }
}
