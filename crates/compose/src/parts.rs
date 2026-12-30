//! Small things that move on top of painted content. The compositor runs all of them; once
//! started they cost the program nothing. Sizes are physical pixels.
use crate::gfx::{Gfx, Layer};
use crate::glass::{fade, go, put, span, ui_color};
use crate::painter::TextStyle;
use smooth_motion::Spring;
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use std::cell::Cell;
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

/// Move a visual to a place, on a spring or at once.
pub fn glide(v: &impl Interface, x: f32, y: f32, on: Option<Spring>) -> Result<()> {
    let v: Visual = v.cast()?;
    match on {
        Some(s) => {
            go(&v, h!("Offset.X"), None, x, Some(s), Duration::ZERO)?;
            go(&v, h!("Offset.Y"), None, y, Some(s), Duration::ZERO)
        }
        None => {
            v.SetOffset(v3(x, y))?;
            put(&v, h!("Offset.X"), x)?;
            put(&v, h!("Offset.Y"), y)
        }
    }
}

/// A rounded outline or highlight that glides from place to place.
pub struct Frame {
    pub visual: ShapeVisual,
    geo: CompositionRoundedRectangleGeometry,
    shape: CompositionSpriteShape,
    line: f32,
    at: Cell<Option<Rect>>,
}

impl Frame {
    /// `line`: thickness of the outline; 0 for a filled highlight.
    pub fn new(gfx: &Gfx, area: (f32, f32), line: f32, col: Color) -> Result<Frame> {
        let c = &gfx.compositor;
        let visual = c.CreateShapeVisual()?;
        visual.SetSize(v2(area.0, area.1))?;
        visual.SetOpacity(0.0)?;
        let geo = c.CreateRoundedRectangleGeometry()?;
        let shape = c.CreateSpriteShapeWithGeometry(&geo)?;
        if line > 0.0 {
            shape.SetStrokeThickness(line)?;
        }
        visual.Shapes()?.Append(&shape)?;
        let f = Frame { visual, geo, shape, line, at: Cell::new(None) };
        f.color(gfx, col)?;
        Ok(f)
    }
    pub fn color(&self, gfx: &Gfx, col: Color) -> Result<()> {
        let b = gfx.compositor.CreateColorBrushWithColor(ui_color(col))?;
        if self.line > 0.0 {
            self.shape.SetStrokeBrush(&b)
        } else {
            self.shape.SetFillBrush(&b)
        }
    }
    pub fn at(&self) -> Option<Rect> {
        self.at.get()
    }
    /// Glides when it is already showing, otherwise appears in place.
    pub fn go(&self, r: Rect, radius: f32, on: Option<Spring>, time: Duration) -> Result<()> {
        let was = self.at.replace(Some(r));
        if was == Some(r) {
            return Ok(());
        }
        let i = self.line / 2.0;
        let a = r.inset(i, i);
        let q = (radius - i).max(0.0).min(a.w / 2.0).min(a.h / 2.0);
        self.geo.SetCornerRadius(v2(q, q))?;
        match on.filter(|_| was.is_some()) {
            Some(k) => self.shape_to(a, k)?,
            None => {
                self.geo.SetOffset(v2(a.x, a.y))?;
                self.geo.SetSize(v2(a.w, a.h))?;
                Self::parts(a).into_iter().try_for_each(|(n, v)| put(&self.geo, n, v))?;
            }
        }
        if was.is_none() {
            fade(&self.visual, None, 1.0, time, Duration::ZERO)?;
        }
        Ok(())
    }
    fn shape_to(&self, a: Rect, on: Spring) -> Result<()> {
        Self::parts(a).into_iter().try_for_each(|(n, v)| go(&self.geo, n, None, v, Some(on), Duration::ZERO))
    }
    fn parts(a: Rect) -> [(&'static HSTRING, f32); 4] {
        [(h!("Offset.X"), a.x), (h!("Offset.Y"), a.y), (h!("Size.X"), a.w), (h!("Size.Y"), a.h)]
    }
    /// Draw in by `by` under a finger, and out again with 0.
    pub fn squeeze(&self, by: f32, on: Option<Spring>) -> Result<()> {
        let i = self.line / 2.0 + by;
        match (self.at.get(), on) {
            (Some(r), Some(s)) => self.shape_to(r.inset(i, i), s),
            _ => Ok(()),
        }
    }
    pub fn hide(&self, time: Duration) -> Result<()> {
        if self.at.take().is_some() {
            fade(&self.visual, None, 0.0, time, Duration::ZERO)?;
        }
        Ok(())
    }
}

/// Bars that dance to the music: round bars, or columns of square pixels that light up from below.
pub struct Wave {
    pub visual: ShapeVisual,
    props: CompositionPropertySet,
    shapes: Vec<CompositionSpriteShape>,
    names: Vec<HSTRING>,
}
/// Pixels in a column.
const CELLS: usize = 4;

impl Wave {
    /// `bars` columns in `r`; `pixels` draws them as squares.
    pub fn new(gfx: &Gfx, r: Rect, col: Color, bars: usize, pixels: bool) -> Result<Wave> {
        let c = &gfx.compositor;
        let visual = c.CreateShapeVisual()?;
        visual.SetSize(v2(r.w, r.h))?;
        visual.SetOffset(v3(r.x, r.y))?;
        let props = c.CreatePropertySet()?;
        let bars = bars.max(1);
        let names: Vec<HSTRING> = (0..bars).map(|i| HSTRING::from(format!("b{i}"))).collect();
        let step = r.w / bars as f32;
        let w = (step * if pixels { 0.78 } else { 0.62 }).round().max(2.0);
        let mut shapes = vec![];
        let expr = |e: String| -> Result<ExpressionAnimation> {
            let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
            e.SetReferenceParameter(h!("p"), &props)?;
            Ok(e)
        };
        for (i, n) in names.iter().enumerate() {
            props.InsertScalar(n, 0.0)?;
            let x = (i as f32 * step + (step - w) / 2.0).round();
            if pixels {
                // Squares from the bottom up; each grows in once the level reaches it.
                let gap = ((r.h - CELLS as f32 * w) / (CELLS as f32 - 1.0)).max(1.0);
                let side = ((r.h - gap * (CELLS as f32 - 1.0)) / CELLS as f32).min(w).floor().max(2.0);
                for k in 0..CELLS {
                    let geo = c.CreateRoundedRectangleGeometry()?;
                    geo.SetCornerRadius(v2(1.0, 1.0))?;
                    geo.SetSize(v2(side, side))?;
                    let y = r.h - (k as f32 + 1.0) * side - k as f32 * gap;
                    let s = c.CreateSpriteShapeWithGeometry(&geo)?;
                    s.SetOffset(v2(x + (w - side) / 2.0, y))?;
                    s.SetCenterPoint(v2(side / 2.0, side / 2.0))?;
                    // The lowest always shows a little, so a quiet column is not empty.
                    let floor = if k == 0 { 0.35 } else { 0.0 };
                    let grow = format!("Clamp(Max({floor}, (p.{n} * {CELLS} - {k}) * 2.5), 0, 1)");
                    s.StartAnimation(h!("Scale"), &expr(format!("Vector2({grow}, {grow})"))?)?;
                    visual.Shapes()?.Append(&s)?;
                    shapes.push(s);
                }
            } else {
                let geo = c.CreateRoundedRectangleGeometry()?;
                geo.SetCornerRadius(v2(w / 2.0, w / 2.0))?;
                let tall = format!("({w} + ({} - {w}) * p.{n})", r.h);
                for (name, e) in [(h!("Size"), format!("Vector2({w}, {tall})")), (h!("Offset"), format!("Vector2({x}, ({} - {tall}) / 2)", r.h))] {
                    geo.StartAnimation(name, &expr(e)?)?;
                }
                let s = c.CreateSpriteShapeWithGeometry(&geo)?;
                visual.Shapes()?.Append(&s)?;
                shapes.push(s);
            }
        }
        let w = Wave { visual, props, shapes, names };
        w.color(gfx, col)?;
        Ok(w)
    }
    pub fn color(&self, gfx: &Gfx, col: Color) -> Result<()> {
        let b = gfx.compositor.CreateColorBrushWithColor(ui_color(col))?;
        self.shapes.iter().try_for_each(|s| s.SetFillBrush(&b))
    }
    /// How many bars it has, which is how many levels it wants.
    pub fn bars(&self) -> usize {
        self.names.len()
    }
    /// Loudness of each bar, 0 to 1; it is reached in `time`. Levels are spread over the bars when their numbers differ.
    pub fn set(&self, levels: &[f32], time: Duration) -> Result<()> {
        let c = self.props.Compositor()?;
        let n = self.names.len();
        for (i, name) in self.names.iter().enumerate() {
            let v = if levels.is_empty() { 0.0 } else { levels[(i * levels.len() / n).min(levels.len() - 1)] };
            // The compositor refuses an animation shorter than a millisecond: put the value at once.
            if time < Duration::from_millis(1) {
                self.props.StopAnimation(name)?;
                self.props.InsertScalar(name, v.clamp(0.0, 1.0))?;
                continue;
            }
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrameWithEasingFunction(1.0, v.clamp(0.0, 1.0), &c.CreateLinearEasingFunction()?)?;
            a.SetDuration(span(time))?;
            self.props.StartAnimation(name, &a)?;
        }
        Ok(())
    }
}

/// A line of text too long for its place, passing by with soft edges.
pub struct Marquee {
    pub visual: SpriteVisual,
    _text: Layer,
    _mask: Layer,
}
impl Marquee {
    pub fn new(gfx: &Rc<Gfx>, r: Rect, scale: f32, text: &str, style: TextStyle) -> Result<Marquee> {
        let c = &gfx.compositor;
        // The edge on the left lies before the text, so its first letter is whole at rest.
        const SOFT: f32 = 8.0;
        let r = rect(r.x - SOFT * scale, r.y, r.w + SOFT * scale, r.h);
        let one = gfx.shared.measure(text, style.size, style.weight, None).0.ceil() + 36.0;
        let (w, h) = (r.w / scale, r.h / scale);
        let line = gfx.layer()?;
        line.paint(one + w, h, scale, |p| {
            p.text(text, rect(SOFT, 0.0, one, h), style);
            p.text(text, rect(SOFT + one, 0.0, one, h), style);
        })?;
        let mask = gfx.layer()?;
        mask.paint(w, h, scale, |p| {
            let white = Color::WHITE;
            p.fill_gradient(p.area(), 0.0, &[(0.0, white.alpha(0.0)), (SOFT / w, white), (0.9, white), (1.0, white.alpha(0.0))], true)
        })?;
        let b = c.CreateMaskBrush()?;
        b.SetSource(line.brush())?;
        b.SetMask(mask.brush())?;
        let visual = c.CreateSpriteVisual()?;
        visual.SetSize(v2(r.w, r.h))?;
        visual.SetOffset(v3(r.x, r.y))?;
        visual.SetBrush(&b)?;
        // Rest, pass by, rest again.
        let a = c.CreateScalarKeyFrameAnimation()?;
        let linear = c.CreateLinearEasingFunction()?;
        let (rest, go) = (3.0, one / 32.0);
        a.InsertKeyFrame(0.0, 0.0)?;
        a.InsertKeyFrame(rest / (rest + go), 0.0)?;
        a.InsertKeyFrameWithEasingFunction(1.0, -(one * scale).round(), &linear)?;
        a.SetDuration(span(Duration::from_secs_f32(rest + go)))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        line.brush().StartAnimation(h!("Offset.X"), &a)?;
        Ok(Marquee { visual, _text: line, _mask: mask })
    }
}

/// Let a strip of scrolled content fade out at the edges of its view instead of being cut off.
/// `scroller` moves the strips, `y` is the strip's place on it, `view` and `total` are heights.
pub fn soft_edges(gfx: &Gfx, strip: &Layer, scroller: &Visual, y: f32, view: f32, total: f32, soft: f32) -> Result<()> {
    let c = &gfx.compositor;
    let g = c.CreateLinearGradientBrush()?;
    g.SetMappingMode(CompositionMappingMode::Absolute)?;
    g.SetStartPoint(v2(0.0, 0.0))?;
    g.SetEndPoint(v2(0.0, view))?;
    let expr = |e: String| -> Result<ExpressionAnimation> {
        let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
        e.SetReferenceParameter(h!("s"), scroller)?;
        Ok(e)
    };
    // Nothing fades at an end that has been reached.
    let top = format!("Clamp(-s.Offset.Y, 0, {soft}) / {view}");
    let bottom = format!("1 - Clamp({total} - {view} + s.Offset.Y, 0, {soft}) / {view}");
    for (a, at) in [(0.0, None), (1.0, Some(top)), (1.0, Some(bottom)), (0.0, None)] {
        let last = g.ColorStops()?.Size()? == 3;
        let s = c.CreateColorGradientStopWithOffsetAndColor(last as u8 as f32, ui_color(Color::WHITE.alpha(a)))?;
        if let Some(e) = at {
            s.StartAnimation(h!("Offset"), &expr(e)?)?;
        }
        g.ColorStops()?.Append(&s)?;
    }
    g.StartAnimation(h!("Offset"), &expr(format!("Vector2(0, -s.Offset.Y - {y})"))?)?;
    let b = c.CreateMaskBrush()?;
    b.SetSource(strip.brush())?;
    b.SetMask(&g)?;
    strip.visual.SetBrush(&b)
}

/// The blinking line in a text field.
pub struct Caret {
    pub visual: SpriteVisual,
}
impl Caret {
    pub fn new(gfx: &Gfx, col: Color) -> Result<Caret> {
        let visual = gfx.compositor.CreateSpriteVisual()?;
        visual.SetBrush(&gfx.compositor.CreateColorBrushWithColor(ui_color(col))?)?;
        Ok(Caret { visual })
    }
    /// Every move starts the blink over, so it is always visible while typing.
    pub fn place(&self, r: Rect) -> Result<()> {
        self.visual.SetOffset(v3(r.x.round(), r.y.round()))?;
        self.visual.SetSize(v2(r.w.max(1.0).round(), r.h.round()))?;
        let c = self.visual.Compositor()?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        let step = c.CreateStepEasingFunctionWithStepCount(1)?;
        a.InsertKeyFrame(0.0, 1.0)?;
        a.InsertKeyFrameWithEasingFunction(0.5, 0.0, &step)?;
        a.InsertKeyFrameWithEasingFunction(1.0, 1.0, &step)?;
        a.SetDuration(span(Duration::from_millis(1060)))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        self.visual.StartAnimation(h!("Opacity"), &a)
    }
}

/// How far the pointer reaches: icons near it grow. One per bar.
pub struct Lens {
    pub props: CompositionPropertySet,
}
impl Lens {
    pub fn new(gfx: &Gfx) -> Result<Lens> {
        let props = gfx.compositor.CreatePropertySet()?;
        props.InsertScalar(h!("x"), 0.0)?;
        props.InsertScalar(h!("k"), 0.0)?;
        Ok(Lens { props })
    }
    /// Let a visual centred at `x` (in the lens' coordinates) grow up to `max` times. `down`: the bar runs
    /// downwards, and `x` is measured along it.
    pub fn attach(&self, v: &Visual, reach: f32, max: f32, down: bool) -> Result<()> {
        let c = v.Compositor()?;
        let near = if down { "Max(0, 1 - Abs(this.Target.Offset.Y + this.Target.Size.Y / 2 - l.x) / r)" } else { "Max(0, 1 - Abs(this.Target.Offset.X + this.Target.Size.X / 2 - l.x) / r)" };
        let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("Vector3(1 + l.k * m * {near} * {near} * (3 - 2 * {near}), 1 + l.k * m * {near} * {near} * (3 - 2 * {near}), 1)")))?;
        e.SetReferenceParameter(h!("l"), &self.props)?;
        e.SetScalarParameter(h!("r"), reach)?;
        e.SetScalarParameter(h!("m"), max - 1.0)?;
        v.StartAnimation(h!("Scale"), &e)
    }
    pub fn follow(&self, x: f32) -> Result<()> {
        self.props.InsertScalar(h!("x"), x)
    }
    /// 1 while the pointer is over the bar, 0 otherwise.
    pub fn strength(&self, k: f32, time: Duration) -> Result<()> {
        let c = self.props.Compositor()?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(1.0, k)?;
        a.SetDuration(span(time.max(Duration::from_millis(1))))?;
        self.props.StartAnimation(h!("k"), &a)
    }
}

/// A small animal drawn as a strip of pictures. The compositor shows one picture at a time and moves it, from
/// keyframes made once: while it plays, the program does nothing.
pub struct Film {
    pub visual: SpriteVisual,
    layer: Layer,
    /// Size of one picture in pixels, and where it rests.
    frame: (f32, f32),
    at: (f32, f32),
}
impl Film {
    /// `r`: the place of the first picture, in pixels. `frame`: one picture's size in units of the interface.
    /// `paint` draws picture `n` into its rectangle.
    pub fn new(gfx: &Rc<Gfx>, r: Rect, frame: (f32, f32), scale: f32, count: usize, mut paint: impl FnMut(&mut crate::Painter, usize, Rect)) -> Result<Film> {
        let layer = gfx.layer()?;
        layer.paint(frame.0 * count as f32, frame.1, scale, |p| {
            for n in 0..count {
                paint(p, n, rect(n as f32 * frame.0, 0.0, frame.0, frame.1));
            }
        })?;
        let visual = gfx.compositor.CreateSpriteVisual()?;
        let px = (frame.0 * scale, frame.1 * scale);
        visual.SetSize(v2(px.0.ceil(), px.1.ceil()))?;
        visual.SetOffset(v3(r.x, r.y))?;
        visual.SetBrush(layer.brush())?;
        // It breathes from the bottom up.
        visual.SetCenterPoint(v3(px.0 / 2.0, px.1))?;
        Ok(Film { visual, layer, frame: px, at: (r.x, r.y) })
    }
    /// Show one picture and stand still.
    pub fn still(&self, n: usize) -> Result<()> {
        for p in [h!("Offset.X"), h!("Offset.Y")] {
            self.layer.brush().StopAnimation(p)?;
            self.visual.StopAnimation(p)?;
        }
        self.visual.StopAnimation(h!("Scale.Y"))?;
        self.layer.brush().SetOffset(v2(-(n as f32) * self.frame.0, 0.0))?;
        self.visual.SetOffset(v3(self.at.0, self.at.1))
    }
    /// Play a script: pictures from `frames` (seconds, picture), places from `moves` (seconds, pixels from the
    /// resting place). After `length` it keeps the last picture and breathes slowly.
    pub fn play(&self, frames: &[(f32, usize)], moves: &[(f32, f32)], length: f32) -> Result<()> {
        let c = &self.visual.Compositor()?;
        let len = length.max(0.1);
        let step = c.CreateStepEasingFunction()?;
        let linear = c.CreateLinearEasingFunction()?;
        let pics = c.CreateScalarKeyFrameAnimation()?;
        if frames.first().is_none_or(|f| f.0 > 0.0) {
            pics.InsertKeyFrame(0.0, 0.0)?;
        }
        for (t, n) in frames {
            pics.InsertKeyFrameWithEasingFunction((t / len).clamp(0.0, 1.0), -(*n as f32) * self.frame.0, &step)?;
        }
        pics.SetDuration(span(Duration::from_secs_f32(len)))?;
        self.layer.brush().StartAnimation(h!("Offset.X"), &pics)?;
        let walk = c.CreateScalarKeyFrameAnimation()?;
        if moves.first().is_none_or(|m| m.0 > 0.0) {
            walk.InsertKeyFrame(0.0, self.at.0)?;
        }
        for (t, x) in moves {
            walk.InsertKeyFrameWithEasingFunction((t / len).clamp(0.0, 1.0), self.at.0 + x, &linear)?;
        }
        walk.SetDuration(span(Duration::from_secs_f32(len)))?;
        self.visual.StartAnimation(h!("Offset.X"), &walk)?;
        // Asleep: a slow breath, starting when the script ends.
        let breathe = c.CreateScalarKeyFrameAnimation()?;
        breathe.InsertKeyFrame(0.0, 1.0)?;
        breathe.InsertKeyFrame(0.5, 1.05)?;
        breathe.InsertKeyFrame(1.0, 1.0)?;
        breathe.SetDuration(span(Duration::from_secs(4)))?;
        breathe.SetDelayTime(span(Duration::from_secs_f32(len)))?;
        breathe.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        self.visual.StartAnimation(h!("Scale.Y"), &breathe)
    }
    /// A little hop, for a click.
    pub fn hop(&self) -> Result<()> {
        let c = &self.visual.Compositor()?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(0.0, self.at.1)?;
        a.InsertKeyFrame(0.4, self.at.1 - self.frame.1 * 0.22)?;
        a.InsertKeyFrame(1.0, self.at.1)?;
        a.SetDuration(span(Duration::from_millis(380)))?;
        self.visual.StartAnimation(h!("Offset.Y"), &a)
    }
}

/// How a spectrum is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpectrumStyle {
    Bars,
    /// A dotted line, each dot riding on its band.
    Line,
    /// Bars standing out of a circle.
    Ring,
}

/// Bands of the music, moved by the compositor from levels set now and then, like `Wave`.
pub struct Spectrum {
    pub visual: ShapeVisual,
    props: CompositionPropertySet,
    shapes: Vec<CompositionSpriteShape>,
    names: Vec<HSTRING>,
}
impl Spectrum {
    pub fn new(gfx: &Gfx, r: Rect, col: Color, bands: usize, style: SpectrumStyle) -> Result<Spectrum> {
        let c = &gfx.compositor;
        let visual = c.CreateShapeVisual()?;
        visual.SetSize(v2(r.w, r.h))?;
        visual.SetOffset(v3(r.x, r.y))?;
        let props = c.CreatePropertySet()?;
        let n = bands.clamp(1, 128);
        let names: Vec<HSTRING> = (0..n).map(|i| HSTRING::from(format!("b{i}"))).collect();
        let expr = |e: String| -> Result<ExpressionAnimation> {
            let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
            e.SetReferenceParameter(h!("p"), &props)?;
            Ok(e)
        };
        let mut shapes = vec![];
        for (i, name) in names.iter().enumerate() {
            props.InsertScalar(name, 0.0)?;
            let geo = c.CreateRoundedRectangleGeometry()?;
            let s = c.CreateSpriteShapeWithGeometry(&geo)?;
            match style {
                SpectrumStyle::Bars => {
                    let step = r.w / n as f32;
                    let w = (step * 0.6).max(1.5);
                    let x = i as f32 * step + (step - w) / 2.0;
                    geo.SetCornerRadius(v2(w / 2.0, w / 2.0))?;
                    let tall = format!("({w} + ({} - {w}) * p.{name})", r.h);
                    geo.StartAnimation(h!("Size"), &expr(format!("Vector2({w}, {tall})"))?)?;
                    // Standing on the bottom edge.
                    geo.StartAnimation(h!("Offset"), &expr(format!("Vector2({x}, {} - {tall})", r.h))?)?;
                }
                SpectrumStyle::Line => {
                    let step = r.w / n as f32;
                    let d = (step * 0.55).clamp(2.0, r.h * 0.12);
                    let x = i as f32 * step + (step - d) / 2.0;
                    geo.SetCornerRadius(v2(d / 2.0, d / 2.0))?;
                    geo.SetSize(v2(d, d))?;
                    geo.StartAnimation(h!("Offset"), &expr(format!("Vector2({x}, ({} - {d}) * (1 - p.{name}) )", r.h))?)?;
                }
                SpectrumStyle::Ring => {
                    let (cx, cy) = (r.w / 2.0, r.h / 2.0);
                    let inner = r.w.min(r.h) * 0.24;
                    let reach = r.w.min(r.h) * 0.5 - inner - 2.0;
                    let w = (std::f32::consts::TAU * inner / n as f32 * 0.55).max(1.5);
                    geo.SetCornerRadius(v2(w / 2.0, w / 2.0))?;
                    let long = format!("({w} + {reach} * p.{name})");
                    geo.StartAnimation(h!("Size"), &expr(format!("Vector2({w}, {long})"))?)?;
                    geo.SetOffset(v2(cx - w / 2.0, cy - inner))?;
                    // Each bar points outwards from the middle; growing goes away from the centre.
                    geo.StartAnimation(h!("Offset"), &expr(format!("Vector2({}, {} - {long})", cx - w / 2.0, cy - inner))?)?;
                    s.SetCenterPoint(v2(cx, cy))?;
                    s.SetRotationAngleInDegrees(i as f32 * 360.0 / n as f32)?;
                }
            }
            visual.Shapes()?.Append(&s)?;
            shapes.push(s);
        }
        let sp = Spectrum { visual, props, shapes, names };
        sp.color(gfx, col)?;
        Ok(sp)
    }
    pub fn color(&self, gfx: &Gfx, col: Color) -> Result<()> {
        let b = gfx.compositor.CreateColorBrushWithColor(ui_color(col))?;
        self.shapes.iter().try_for_each(|s| s.SetFillBrush(&b))
    }
    pub fn bands(&self) -> usize {
        self.names.len()
    }
    /// Loudness of each band, 0 to 1, reached in `time`; levels are spread over the bands when their numbers differ.
    pub fn set(&self, levels: &[f32], time: Duration) -> Result<()> {
        let c = self.props.Compositor()?;
        let n = self.names.len();
        for (i, name) in self.names.iter().enumerate() {
            let v = if levels.is_empty() { 0.0 } else { levels[(i * levels.len() / n).min(levels.len() - 1)] };
            if time < Duration::from_millis(1) {
                self.props.StopAnimation(name)?;
                self.props.InsertScalar(name, v.clamp(0.0, 1.0))?;
                continue;
            }
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrameWithEasingFunction(1.0, v.clamp(0.0, 1.0), &c.CreateLinearEasingFunction()?)?;
            a.SetDuration(span(time))?;
            self.props.StartAnimation(name, &a)?;
        }
        Ok(())
    }
    /// Fade out while nothing plays, and back in.
    pub fn quiet(&self, on: bool, time: Duration) -> Result<()> {
        fade(&self.visual, None, if on { 0.0 } else { 1.0 }, time, Duration::ZERO)
    }
}

/// Turn a visual round its centre for ever, once every `period`. Pausing keeps the angle it has reached; while
/// paused the compositor has nothing to draw.
pub fn spin(v: &Visual, period: Duration, on: bool) -> Result<()> {
    let name = h!("RotationAngleInDegrees");
    if let Ok(ctl) = v.TryGetAnimationController(name) {
        return if on { ctl.Resume() } else { ctl.Pause() };
    }
    let c = v.Compositor()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    a.InsertKeyFrameWithEasingFunction(0.0, 0.0, &c.CreateLinearEasingFunction()?)?;
    a.InsertKeyFrameWithEasingFunction(1.0, 360.0, &c.CreateLinearEasingFunction()?)?;
    a.SetDuration(span(period))?;
    a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    v.StartAnimation(name, &a)?;
    if !on {
        v.TryGetAnimationController(name)?.Pause()?;
    }
    Ok(())
}
