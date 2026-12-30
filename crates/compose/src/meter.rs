//! The place in a song and the picture behind a music card. Each is painted once and moved by the compositor:
//! a playing song is one linear animation from where it is to its end, started again only when the player says
//! something new (pause, seek, another speed). Sizes are physical pixels.
use crate::gfx::{Gfx, Layer};
use crate::glass::{fade, go, put, span};
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn v3(x: f32, y: f32) -> Vector3 {
    Vector3 { X: x, Y: y, Z: 0.0 }
}

/// How the place in a song is drawn.
#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    /// A line that ripples while playing.
    Wave,
    /// Small squares that fill up.
    Pixels,
    /// A glowing head with a short tail.
    Comet,
    /// Bars like a waveform, from these heights (0 to 1).
    Shape(Vec<f32>),
    Simple,
    /// A row of hearts that fills one by one; the glyph of a full and of an empty heart.
    Hearts(char, char),
}

/// A progress bar run by the compositor.
pub struct Progress {
    pub visual: ContainerVisual,
    props: CompositionPropertySet,
    _layers: Vec<Layer>,
    /// Dimmed while paused.
    quiet: Vec<Visual>,
    /// The ripple, and the flat line that takes its place while paused.
    wave: Option<(Visual, Visual, f32)>,
    /// Flattened while paused.
    squash: Vec<Visual>,
    /// The comet's glow.
    glow: Option<Visual>,
}

const SPEED: f32 = 1.2;

impl Progress {
    /// `r` in pixels, `k` pixels per unit. `fill` is the colour of what has been played, `track` of the rest.
    pub fn new(gfx: &Rc<Gfx>, r: Rect, k: f32, look: &Look, fill: Color, track: Color) -> Result<Progress> {
        let c = &gfx.compositor;
        let visual = c.CreateContainerVisual()?;
        visual.SetOffset(v3(r.x, r.y))?;
        visual.SetSize(v2(r.w, r.h))?;
        visual.SetClip(&c.CreateInsetClip()?)?;
        let props = c.CreatePropertySet()?;
        props.InsertScalar(h!("p"), 0.0)?;
        let (w, h) = (r.w / k, r.h / k);
        let kids = visual.Children()?;
        let mut layers = vec![];
        let mut quiet = vec![];
        let mut squash = vec![];
        let (mut wave, mut glow) = (None, None);
        let expr = |e: String| -> Result<ExpressionAnimation> {
            let a = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
            a.SetReferenceParameter(h!("p"), &props)?;
            Ok(a)
        };
        // One painted picture, added to `host`.
        let picture = |host: &VisualCollection, pw: f32, draw: &dyn Fn(&mut crate::Painter)| -> Result<Layer> {
            let l = gfx.layer()?;
            l.paint(pw, h, k, |p| draw(p))?;
            host.InsertAtTop(&l.visual)?;
            Ok(l)
        };
        // What has been played: a box cut at the place, continuously or a whole cell at a time.
        let played = |cells: Option<usize>| -> Result<ContainerVisual> {
            let b = c.CreateContainerVisual()?;
            b.SetSize(v2(r.w, r.h))?;
            let clip = c.CreateInsetClip()?;
            let q = match cells {
                Some(n) => format!("Floor(p.p * {n} + 0.0001) / {n}"),
                None => "Clamp(p.p, 0, 1)".into(),
            };
            clip.StartAnimation(h!("RightInset"), &expr(format!("{} * (1 - {q})", r.w))?)?;
            b.SetClip(&clip)?;
            kids.InsertAtTop(&b)?;
            Ok(b)
        };
        let mid = h / 2.0;
        match look {
            Look::Simple | Look::Wave => {
                let line = 3.0;
                let bar = rect(0.0, mid - line / 2.0, w, line);
                layers.push(picture(&kids, w, &|p| p.fill(bar, line / 2.0, track))?);
                let b = played(None)?;
                let flat = picture(&b.Children()?, w, &|p| p.fill(bar, line / 2.0, fill))?;
                if *look == Look::Wave {
                    // Two periods more than needed, so it can slide by one forever.
                    let period = 16.0;
                    let n = ((w + 2.0 * period) / period * 8.0) as usize;
                    let values: Vec<f32> = (0..=n).map(|i| 0.5 + 0.5 * (std::f32::consts::TAU * i as f32 / 8.0).sin()).collect();
                    let ww = w + 2.0 * period;
                    let ripple = picture(&b.Children()?, ww, &|p| p.chart(rect(0.0, mid - 3.5, ww, 7.0), &values, 2.6, fill, false))?;
                    wave = Some((ripple.visual.cast()?, flat.visual.cast()?, period * k));
                    ripple.visual.SetOpacity(0.0)?;
                    layers.push(ripple);
                }
                quiet.push(b.cast()?);
                layers.push(flat);
                // The knob at the place.
                let d = if *look == Look::Wave { 4.0 } else { 10.0 };
                let knob = picture(&kids, d + 2.0, &|p| {
                    if *look == Look::Wave {
                        p.fill(rect(1.0, mid - 7.0, d, 14.0), d / 2.0, fill);
                    } else {
                        p.circle(1.0 + d / 2.0, mid, d / 2.0, fill);
                    }
                })?;
                knob.visual.StartAnimation(h!("Offset.X"), &expr(format!("Clamp(p.p, 0, 1) * {} - {}", r.w, (d / 2.0 + 1.0) * k))?)?;
                layers.push(knob);
            }
            Look::Pixels | Look::Hearts(..) => {
                let (size, step) = if matches!(look, Look::Pixels) { (5.0, 7.0) } else { (11.0, 14.0) };
                let n = ((w + step - size) / step).floor().max(1.0) as usize;
                // Spread evenly over the width.
                let step = if n > 1 { (w - size) / (n - 1) as f32 } else { 0.0 };
                let cells = |p: &mut crate::Painter, col: Color, full: bool| {
                    for i in 0..n {
                        let x = i as f32 * step;
                        match look {
                            Look::Hearts(on, off) => p.icon(if full { *on } else { *off }, rect(x, mid - size / 2.0, size, size), size, col),
                            _ => p.fill(rect(x, mid - size / 2.0, size, size), 1.2, col),
                        }
                    }
                };
                layers.push(picture(&kids, w, &|p| cells(p, track, false))?);
                let b = played(Some(n))?;
                layers.push(picture(&b.Children()?, w, &|p| cells(p, fill, true))?);
                quiet.push(b.cast()?);
            }
            Look::Comet => {
                let line = 2.0;
                let bar = rect(0.0, mid - line / 2.0, w, line);
                layers.push(picture(&kids, w, &|p| p.fill(bar, 1.0, track))?);
                let b = played(None)?;
                layers.push(picture(&b.Children()?, w, &|p| p.fill(bar, 1.0, fill.alpha(fill.a * 0.35)))?);
                quiet.push(b.cast()?);
                // The tail fades in towards the head.
                let tail = 46.0f32.min(w);
                let t = picture(&kids, tail, &|p| p.fill_gradient(rect(0.0, mid - 1.5, tail, 3.0), 1.5, &[(0.0, fill.alpha(0.0)), (1.0, fill)], true))?;
                t.visual.StartAnimation(h!("Offset.X"), &expr(format!("Clamp(p.p, 0, 1) * {} - {}", r.w, tail * k))?)?;
                quiet.push(t.visual.cast()?);
                layers.push(t);
                let g = h.min(18.0);
                let head = picture(&kids, g, &|p| {
                    for (rad, a) in [(g / 2.0, 0.10), (g * 0.36, 0.18), (g * 0.24, 0.35), (2.6, 1.0)] {
                        p.circle(g / 2.0, mid, rad, if a == 1.0 { Color::WHITE.mix(fill, 0.35) } else { fill.alpha(a) });
                    }
                })?;
                head.visual.StartAnimation(h!("Offset.X"), &expr(format!("Clamp(p.p, 0, 1) * {} - {}", r.w, g / 2.0 * k))?)?;
                glow = Some(head.visual.cast()?);
                layers.push(head);
            }
            Look::Shape(heights) => {
                let n = heights.len().max(1);
                let step = w / n as f32;
                let bw = (step * 0.6).max(1.5);
                let bars = |p: &mut crate::Painter, col: Color| {
                    for (i, v) in heights.iter().enumerate() {
                        let bh = (v.clamp(0.0, 1.0) * h).max(2.0);
                        p.fill(rect(i as f32 * step + (step - bw) / 2.0, mid - bh / 2.0, bw, bh), bw / 2.0, col);
                    }
                };
                let t = picture(&kids, w, &|p| bars(p, track))?;
                let b = played(None)?;
                layers.push(picture(&b.Children()?, w, &|p| bars(p, fill))?);
                for v in [t.visual.cast::<Visual>()?, b.cast()?] {
                    v.SetCenterPoint(v3(0.0, r.h / 2.0))?;
                    squash.push(v);
                }
                layers.push(t);
            }
        }
        Ok(Progress { visual, props, _layers: layers, quiet, wave, squash, glow })
    }

    /// Show the place `at` (0 to 1). While playing it moves on by itself and reaches the end in `left` seconds.
    /// Paused, or with reduced motion, everything lies flat and quiet.
    pub fn run(&self, at: f32, left: Option<f32>, playing: bool, reduced: bool) -> Result<()> {
        let c = self.props.Compositor()?;
        let at = at.clamp(0.0, 1.0);
        match left.filter(|l| playing && *l > 0.05 && l.is_finite()) {
            Some(l) => {
                let a = c.CreateScalarKeyFrameAnimation()?;
                a.InsertKeyFrame(0.0, at)?;
                a.InsertKeyFrameWithEasingFunction(1.0, 1.0, &c.CreateLinearEasingFunction()?)?;
                a.SetDuration(span(Duration::from_secs_f32(l.min(6.0 * 3600.0))))?;
                self.props.StartAnimation(h!("p"), &a)?;
            }
            None => put(&self.props, h!("p"), at)?,
        }
        let time = if reduced { Duration::ZERO } else { Duration::from_millis(260) };
        for v in &self.quiet {
            fade(v, None, if playing { 1.0 } else { 0.55 }, time, Duration::ZERO)?;
        }
        if let Some(g) = &self.glow {
            fade(g, None, if playing { 1.0 } else { 0.35 }, time, Duration::ZERO)?;
        }
        for v in &self.squash {
            let s = if playing { 1.0 } else { 0.3 };
            if time.is_zero() {
                v.SetScale(Vector3 { X: 1.0, Y: s, Z: 1.0 })?;
            } else {
                let a = c.CreateVector3KeyFrameAnimation()?;
                a.InsertKeyFrame(1.0, Vector3 { X: 1.0, Y: s, Z: 1.0 })?;
                a.SetDuration(span(time))?;
                v.StartAnimation(h!("Scale"), &a)?;
            }
        }
        if let Some((ripple, flat, period)) = &self.wave {
            let moving = playing && !reduced;
            fade(ripple, None, if moving { 1.0 } else { 0.0 }, time, Duration::ZERO)?;
            fade(flat, None, if moving { 0.0 } else { 1.0 }, time, Duration::ZERO)?;
            if moving {
                let a = c.CreateScalarKeyFrameAnimation()?;
                a.InsertKeyFrame(0.0, 0.0)?;
                a.InsertKeyFrameWithEasingFunction(1.0, -period, &c.CreateLinearEasingFunction()?)?;
                a.SetDuration(span(Duration::from_secs_f32(SPEED)))?;
                a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
                ripple.StartAnimation(h!("Offset.X"), &a)?;
            } else {
                ripple.StopAnimation(h!("Offset.X"))?;
            }
        }
        Ok(())
    }
}

/// The cover's colours as a soft picture behind a card: a few pixels, painted once, stretched by the compositor
/// and cut to the card's corners.
pub struct Soft {
    pub visual: SpriteVisual,
    _layer: Layer,
}
impl Soft {
    /// `bgra` is premultiplied, `side`×`side`. `r` and `radius` in pixels.
    pub fn new(gfx: &Rc<Gfx>, side: u32, bgra: &[u8], r: Rect, radius: f32) -> Result<Soft> {
        let c = &gfx.compositor;
        let layer = gfx.layer()?;
        layer.paint(side as f32, side as f32, 1.0, |p| p.raw(side, side, bgra))?;
        layer.stretch()?;
        let visual = layer.visual.clone();
        visual.SetOffset(v3(r.x, r.y))?;
        visual.SetSize(v2(r.w, r.h))?;
        let geo = c.CreateRoundedRectangleGeometry()?;
        geo.SetSize(v2(r.w, r.h))?;
        geo.SetCornerRadius(v2(radius, radius))?;
        visual.SetClip(&c.CreateGeometricClipWithGeometry(&geo)?)?;
        Ok(Soft { visual, _layer: layer })
    }
}

/// One still of a progress bar, as the compositor would show it at `at`, for pictures of a view.
/// `r` in units of the painter.
pub fn still(p: &mut crate::Painter, r: Rect, look: &Look, at: f32, fill: Color, track: Color, playing: bool) {
    let at = at.clamp(0.0, 1.0);
    let (w, h, mid) = (r.w, r.h, r.y + r.h / 2.0);
    let quiet = |c: Color| if playing { c } else { c.alpha(c.a * 0.55) };
    let played = |p: &mut crate::Painter, upto: f32, draw: &dyn Fn(&mut crate::Painter)| {
        p.clip(rect(r.x, r.y, w * upto, h));
        draw(p);
        p.unclip();
    };
    match look {
        Look::Simple | Look::Wave => {
            let line = 3.0;
            let bar = rect(r.x, mid - line / 2.0, w, line);
            p.fill(bar, line / 2.0, track);
            if *look == Look::Wave && playing {
                let n = (w / 16.0 * 8.0) as usize;
                let values: Vec<f32> = (0..=n).map(|i| 0.5 + 0.5 * (std::f32::consts::TAU * i as f32 / 8.0).sin()).collect();
                played(p, at, &|p| p.chart(rect(r.x, mid - 3.5, w, 7.0), &values, 2.6, fill, false));
            } else {
                played(p, at, &|p| p.fill(bar, line / 2.0, quiet(fill)));
            }
            let x = r.x + w * at;
            if *look == Look::Wave {
                p.fill(rect(x - 2.0, mid - 7.0, 4.0, 14.0), 2.0, fill);
            } else {
                p.circle(x, mid, 5.0, fill);
            }
        }
        Look::Pixels | Look::Hearts(..) => {
            let (size, step) = if matches!(look, Look::Pixels) { (5.0, 7.0) } else { (11.0, 14.0) };
            let n = ((w + step - size) / step).floor().max(1.0) as usize;
            let step = if n > 1 { (w - size) / (n - 1) as f32 } else { 0.0 };
            let full = ((at * n as f32) + 0.0001).floor() as usize;
            for i in 0..n {
                let on = i < full;
                let col = if on { quiet(fill) } else { track };
                let cell = rect(r.x + i as f32 * step, mid - size / 2.0, size, size);
                match look {
                    Look::Hearts(a, b) => p.icon(if on { *a } else { *b }, cell, size, col),
                    _ => p.fill(cell, 1.2, col),
                }
            }
        }
        Look::Comet => {
            let bar = rect(r.x, mid - 1.0, w, 2.0);
            p.fill(bar, 1.0, track);
            played(p, at, &|p| p.fill(bar, 1.0, quiet(fill.alpha(fill.a * 0.35))));
            let x = r.x + w * at;
            let tail = 46.0f32.min(w);
            p.fill_gradient(rect(x - tail, mid - 1.5, tail, 3.0), 1.5, &[(0.0, fill.alpha(0.0)), (1.0, quiet(fill))], true);
            let g = h.min(18.0);
            let dim = if playing { 1.0 } else { 0.35 };
            for (rad, a) in [(g / 2.0, 0.10), (g * 0.36, 0.18), (g * 0.24, 0.35), (2.6, 1.0)] {
                p.circle(x, mid, rad, if a == 1.0 { Color::WHITE.mix(fill, 0.35) } else { fill.alpha(a * dim) });
            }
        }
        Look::Shape(heights) => {
            let n = heights.len().max(1);
            let step = w / n as f32;
            let bw = (step * 0.6).max(1.5);
            let squash = if playing { 1.0 } else { 0.3 };
            let bars = |p: &mut crate::Painter, col: Color| {
                for (i, v) in heights.iter().enumerate() {
                    let bh = (v.clamp(0.0, 1.0) * h * squash).max(2.0);
                    p.fill(rect(r.x + i as f32 * step + (step - bw) / 2.0, mid - bh / 2.0, bw, bh), bw / 2.0, col);
                }
            };
            bars(p, track);
            played(p, at, &|p| bars(p, fill));
        }
    }
}

/// How far a piece of work has got (live tiles): a bar or a ring. The length springs to each new value in the
/// compositor; while nobody knows how far it is, a short piece goes slowly round or back and forth, started once
/// and run by the compositor alone. Sizes are physical pixels.
pub struct Gauge {
    pub visual: ShapeVisual,
    /// The bar's fill, or the ring's arc.
    fill: CompositionSpriteShape,
    bar: Option<CompositionRoundedRectangleGeometry>,
    arc: Option<CompositionEllipseGeometry>,
    r: Rect,
    line: f32,
    /// `Some(None)`: unknown; `None`: not shown yet.
    at: std::cell::Cell<Option<Option<f32>>>,
}

/// One turn, or one way and back, of the piece that says "unknown".
const CALM: Duration = Duration::from_millis(2400);

impl Gauge {
    /// A ring when `ring`, else a bar; `line` is its thickness.
    pub fn new(gfx: &Rc<Gfx>, r: Rect, ring: bool, line: f32, fill: Color, track: Color) -> Result<Gauge> {
        let c = &gfx.compositor;
        let visual = c.CreateShapeVisual()?;
        visual.SetOffset(v3(r.x, r.y))?;
        visual.SetSize(v2(r.w, r.h))?;
        let brush = |col: Color| c.CreateColorBrushWithColor(crate::glass::ui_color(col));
        let shapes = visual.Shapes()?;
        if ring {
            let d = r.w.min(r.h);
            let make = || -> Result<(CompositionEllipseGeometry, CompositionSpriteShape)> {
                let g = c.CreateEllipseGeometry()?;
                g.SetCenter(v2(r.w / 2.0, r.h / 2.0))?;
                g.SetRadius(v2((d - line) / 2.0, (d - line) / 2.0))?;
                let s = c.CreateSpriteShapeWithGeometry(&g)?;
                s.SetStrokeThickness(line)?;
                s.SetCenterPoint(v2(r.w / 2.0, r.h / 2.0))?;
                Ok((g, s))
            };
            let (_, t) = make()?;
            t.SetStrokeBrush(&brush(track)?)?;
            shapes.Append(&t)?;
            let (g, s) = make()?;
            s.SetStrokeBrush(&brush(fill)?)?;
            s.SetStrokeStartCap(CompositionStrokeCap::Round)?;
            s.SetStrokeEndCap(CompositionStrokeCap::Round)?;
            // From the top, clockwise.
            s.SetRotationAngleInDegrees(-90.0)?;
            g.SetTrimEnd(0.0)?;
            shapes.Append(&s)?;
            return Ok(Gauge { visual, fill: s, bar: None, arc: Some(g), r, line, at: Default::default() });
        }
        let q = line / 2.0;
        let y = (r.h - line) / 2.0;
        let t = c.CreateRoundedRectangleGeometry()?;
        t.SetOffset(v2(0.0, y))?;
        t.SetSize(v2(r.w, line))?;
        t.SetCornerRadius(v2(q, q))?;
        let ts = c.CreateSpriteShapeWithGeometry(&t)?;
        ts.SetFillBrush(&brush(track)?)?;
        shapes.Append(&ts)?;
        let g = c.CreateRoundedRectangleGeometry()?;
        g.SetOffset(v2(0.0, y))?;
        g.SetSize(v2(0.0, line))?;
        g.SetCornerRadius(v2(q, q))?;
        let s = c.CreateSpriteShapeWithGeometry(&g)?;
        s.SetFillBrush(&brush(fill)?)?;
        shapes.Append(&s)?;
        Ok(Gauge { visual, fill: s, bar: Some(g), arc: None, r, line, at: Default::default() })
    }

    /// Show `at` (0 to 1), or that it is not known. Known values spring there from wherever the last one is.
    pub fn set(&self, at: Option<f32>, spring: Option<smooth_motion::Spring>, reduced: bool) -> Result<()> {
        let was = self.at.replace(Some(at));
        if was == Some(at) {
            return Ok(());
        }
        let spring = spring.filter(|_| was.is_some() && !reduced);
        let c = self.visual.Compositor()?;
        let lin = c.CreateLinearEasingFunction()?;
        let calm = |a: &ScalarKeyFrameAnimation| -> Result<()> {
            a.SetDuration(span(CALM))?;
            a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            Ok(())
        };
        match (&self.arc, &self.bar, at) {
            (Some(g), _, Some(p)) => {
                if was.is_some_and(|w| w.is_none()) {
                    // The turning piece stops where the ring starts.
                    put(&self.fill, h!("RotationAngleInDegrees"), -90.0)?;
                    put(g, h!("TrimEnd"), 0.25)?;
                }
                go(g, h!("TrimEnd"), None, p.clamp(0.0, 1.0), spring, Duration::ZERO)
            }
            (Some(g), _, None) => {
                put(g, h!("TrimEnd"), 0.25)?;
                if reduced {
                    return put(&self.fill, h!("RotationAngleInDegrees"), -90.0);
                }
                let a = c.CreateScalarKeyFrameAnimation()?;
                a.InsertKeyFrameWithEasingFunction(0.0, -90.0, &lin)?;
                a.InsertKeyFrameWithEasingFunction(1.0, 270.0, &lin)?;
                calm(&a)?;
                self.fill.StartAnimation(h!("RotationAngleInDegrees"), &a)
            }
            (_, Some(g), Some(p)) => {
                if was.is_some_and(|w| w.is_none()) {
                    put(g, h!("Offset.X"), 0.0)?;
                }
                // Never shorter than its own roundness, unless there is nothing at all.
                let w = if p <= 0.0 { 0.0 } else { (self.r.w * p.min(1.0)).max(self.line) };
                go(g, h!("Size.X"), None, w, spring, Duration::ZERO)
            }
            (_, Some(g), None) => {
                let piece = (self.r.w * 0.3).round();
                put(g, h!("Size.X"), piece)?;
                if reduced {
                    return put(g, h!("Offset.X"), 0.0);
                }
                let ease = c.CreateCubicBezierEasingFunction(v2(0.45, 0.0), v2(0.55, 1.0))?;
                let a = c.CreateScalarKeyFrameAnimation()?;
                a.InsertKeyFrameWithEasingFunction(0.0, 0.0, &ease)?;
                a.InsertKeyFrameWithEasingFunction(0.5, self.r.w - piece, &ease)?;
                a.InsertKeyFrameWithEasingFunction(1.0, 0.0, &ease)?;
                calm(&a)?;
                g.StartAnimation(h!("Offset.X"), &a)
            }
            _ => Ok(()),
        }
    }
}
