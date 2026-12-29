//! A piece of glass: backdrop, tint, rim, shadow and content that all follow one shape.
//!
//! The shape is five numbers in one property set. Springs run on those numbers inside the
//! compositor, and everything else is an expression of them, so no part can lag behind another.
use crate::effect::Effect;
use crate::gfx::Gfx;
use smooth_motion::{Animated, Spring};
use smooth_shapes::color::{Color, Palette};
use smooth_shapes::{rect, Rect};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Foundation::{IReference, PropertyValue, TimeSpan};
use windows::Graphics::Effects::IGraphicsEffectSource;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

pub fn ui_color(c: Color) -> windows::UI::Color {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    windows::UI::Color { A: q(c.a), R: q(c.r), G: q(c.g), B: q(c.b) }
}
pub fn single(v: f32) -> Result<IReference<f32>> {
    PropertyValue::CreateSingle(v)?.cast()
}
pub fn span(d: Duration) -> TimeSpan {
    TimeSpan { Duration: (d.as_nanos() / 100) as i64 }
}

/// How the glass is made; shared by all pieces on one screen.
#[derive(Clone)]
pub enum Backdrop {
    /// What is behind the window, blurred live by the compositor.
    Live,
    /// The wallpaper, blurred once. Placed at the origin of the overlay.
    Wallpaper(CompositionBrush),
    Solid,
    /// What is behind, not blurred: only the tint is drawn.
    Clear,
    /// A painted picture that fills the glass, such as brushed metal.
    Painted(CompositionBrush),
}

pub struct GlassStyle {
    pub backdrop: Backdrop,
    pub shadow: CompositionNineGridBrush,
    pub shadow_reach: f32,
    /// Live glass: how colourful what is behind looks, 1 as Windows gives it.
    pub saturation: f32,
    /// Live glass: blur added to the one Windows gives, as a deviation in pixels. 0 adds nothing.
    pub more_blur: f32,
}

impl GlassStyle {
    pub fn new(gfx: &Rc<Gfx>, backdrop: Backdrop, scale: f32, strength: f32) -> Result<GlassStyle> {
        let (reach, corner) = ((34.0 * scale).round(), (22.0 * scale).round());
        let inset = reach + corner;
        let n = (inset * 2.0) as u32 + 2;
        let px = shadow_pixels(n, reach, corner, strength);
        let layer = gfx.layer()?;
        layer.paint(n as f32, n as f32, 1.0, |p| p.raw(n, n, &px))?;
        layer.stretch()?;
        let nine = gfx.compositor.CreateNineGridBrush()?;
        nine.SetInsets(inset)?;
        nine.SetSource(layer.brush())?;
        Ok(GlassStyle { backdrop, shadow: nine, shadow_reach: reach, saturation: 1.0, more_blur: 0.0 })
    }
}

fn shadow_pixels(n: u32, reach: f32, corner: f32, strength: f32) -> Vec<u8> {
    let half = n as f32 / 2.0;
    let edge = half - reach;
    let mut out = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let (px, py) = ((x as f32 + 0.5 - half).abs(), (y as f32 + 0.5 - half).abs());
            let (qx, qy) = (px - edge + corner, py - edge + corner);
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - corner;
            // A wide soft fall-off plus a tight contact shadow.
            let soft = (1.0 - (d / reach + 0.12).clamp(0.0, 1.0)).powi(3) * 0.62;
            let tight = (1.0 - (d / (reach * 0.22)).clamp(0.0, 1.0)).powi(2) * 0.30;
            let a = ((soft + tight) * strength).clamp(0.0, 1.0);
            out.extend_from_slice(&[0, 0, 0, (a * 255.0).round() as u8]);
        }
    }
    out
}

/// Where a piece of glass is, in physical pixels of its overlay. `ax`/`ay` say which point of it
/// stays put while it grows: `(0.5, 1.0)` is the middle of the bottom edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub rect: Rect,
    pub radius: f32,
}

pub struct Glass {
    gfx: Rc<Gfx>,
    pub root: ContainerVisual,
    props: CompositionPropertySet,
    backdrop: SpriteVisual,
    /// A nearly opaque layer over the backdrop, for when a maximised window touches the bar.
    veil: SpriteVisual,
    /// 0 see-through, 1 turning solid, 2 solid (backdrop hidden), 3 turning back.
    solid: Cell<u8>,
    tint: SpriteVisual,
    shadow: SpriteVisual,
    rim: ShapeVisual,
    /// Clipped to the shape; its origin is the overlay's origin.
    pub content: ContainerVisual,
    /// Not clipped; its origin is the overlay's origin too.
    pub above: ContainerVisual,
    anchor: Cell<(f32, f32)>,
    values: RefCell<[Animated; 5]>,
    visible: Cell<bool>,
    pressed: Cell<bool>,
    lifted: Cell<(f32, f32)>,
    fade_until: Cell<Option<Instant>>,
    /// Blurs what other glass of the same window shows underneath.
    frost: RefCell<Option<SpriteVisual>>,
    /// The two inward curves of a notch, and the edge it is attached to.
    wings: RefCell<Vec<Wing>>,
    edge: Cell<Option<(f32, f32)>>,
    top_tint: Cell<Color>,
    /// Only the content shows: no backdrop, tint, rim or shadow.
    bare: Cell<bool>,
    /// The neck that joins a panel to the bar while it rises out of it (T10), built on the first drop.
    neck: RefCell<Option<Neck>>,
    /// How strong the neck is: 1 joined, 0 let go. Runs on a spring like the five numbers.
    strength: RefCell<Animated>,
    /// The tint at both ends of the glass, for the neck.
    tints: Cell<(Color, Color)>,
    /// The backdrop is a picture laid over the whole screen (wallpaper, metal), so it cannot be drawn in a box.
    whole: Cell<bool>,
}

/// The edge of the screen a bar is on, for a drop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Bottom,
    Top,
    Left,
    Right,
}

/// Where a panel is joined to the bar while it rises out of it, in pixels of the overlay (T10).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Join {
    pub side: Side,
    /// Along the bar: the middle of what the panel rises from.
    pub along: f32,
    /// Across: the side of the bar part it rises from, the one away from the edge.
    pub line: f32,
    /// How wide the neck is where it starts.
    pub width: f32,
}

/// The neck: a body and four inward curves, each the layers of the glass again, clipped. Where they are is worked
/// out by the compositor from the glass's five numbers and the strength, in `k`.
struct Neck {
    visual: ContainerVisual,
    k: CompositionPropertySet,
    side: Side,
    pieces: Vec<(SpriteVisual, SpriteVisual)>,
    /// The box around the whole neck: the pieces draw the backdrop only there, not over the whole screen.
    bounds: (ExpressionAnimation, ExpressionAnimation),
}

/// One inward curve of a notch: the layers of the glass again, clipped to the curve.
struct Wing {
    visual: ContainerVisual,
    back: SpriteVisual,
    veil: SpriteVisual,
    tint: SpriteVisual,
}

/// How far the rounding is pushed past the edge a notch is attached to: more than any corner.
const FLAT: f32 = 64.0;
/// The size of a notch's curves against its corner radius.
const CURVE: f32 = 0.7;

const NAMES: [&HSTRING; 5] = [h!("px"), h!("py"), h!("w"), h!("h"), h!("r")];

impl Glass {
    pub fn new(gfx: &Rc<Gfx>, overlay: (f32, f32)) -> Result<Glass> {
        let c = &gfx.compositor;
        let props = c.CreatePropertySet()?;
        for n in NAMES.iter().chain(&[h!("ax"), h!("ay"), h!("nx"), h!("ny"), h!("n")]) {
            props.InsertScalar(n, 0.0)?;
        }
        let expr = |e: &HSTRING| -> Result<ExpressionAnimation> {
            let x = c.CreateExpressionAnimationWithExpression(e)?;
            x.SetReferenceParameter(h!("g"), &props)?;
            Ok(x)
        };
        let pos3 = expr(&HSTRING::from("Vector3(g.px - g.w * g.ax, g.py - g.h * g.ay, 0)"))?;
        let size = expr(h!("Vector2(g.w, g.h)"))?;
        let radius = expr(h!("Vector2(Min(g.r, g.h / 2), Min(g.r, g.h / 2))"))?;

        // A notch is flat where it meets the edge (`nx`, `ny` point at that edge): the rounding is pushed past it.
        let geo = c.CreateRoundedRectangleGeometry()?;
        geo.StartAnimation(h!("Offset"), &expr(&HSTRING::from(format!("Vector2(g.px - g.w * g.ax + Min(g.nx, 0) * {FLAT}, g.py - g.h * g.ay + Min(g.ny, 0) * {FLAT})")))?)?;
        geo.StartAnimation(h!("Size"), &expr(&HSTRING::from(format!("Vector2(g.w + Abs(g.nx) * {FLAT}, g.h + Abs(g.ny) * {FLAT})")))?)?;
        geo.StartAnimation(h!("CornerRadius"), &radius)?;

        let root = c.CreateContainerVisual()?;
        let shadow = c.CreateSpriteVisual()?;
        let body = c.CreateContainerVisual()?;
        body.SetSize(Vector2 { X: overlay.0, Y: overlay.1 })?;
        body.SetClip(&c.CreateGeometricClipWithGeometry(&geo)?)?;
        let (backdrop, veil, tint) = (c.CreateSpriteVisual()?, c.CreateSpriteVisual()?, c.CreateSpriteVisual()?);
        veil.SetIsVisible(false)?;
        for v in [&backdrop, &veil, &tint] {
            v.StartAnimation(h!("Offset"), &pos3)?;
            v.StartAnimation(h!("Size"), &size)?;
            body.Children()?.InsertAtTop(v)?;
        }
        let content = c.CreateContainerVisual()?;
        body.Children()?.InsertAtTop(&content)?;
        let above = c.CreateContainerVisual()?;

        let rim = c.CreateShapeVisual()?;
        rim.SetSize(Vector2 { X: overlay.0, Y: overlay.1 })?;
        let line = c.CreateRoundedRectangleGeometry()?;
        line.StartAnimation(h!("Offset"), &expr(&HSTRING::from(format!("Vector2(g.px - g.w * g.ax + 0.5 + Min(g.nx, 0) * {FLAT}, g.py - g.h * g.ay + 0.5 + Min(g.ny, 0) * {FLAT})")))?)?;
        line.StartAnimation(h!("Size"), &expr(&HSTRING::from(format!("Vector2(Max(g.w - 1 + Abs(g.nx) * {FLAT}, 0), Max(g.h - 1 + Abs(g.ny) * {FLAT}, 0))")))?)?;
        line.StartAnimation(h!("CornerRadius"), &expr(h!("Vector2(Min(g.r, g.h / 2) - 0.5, Min(g.r, g.h / 2) - 0.5)"))?)?;
        let shape = c.CreateSpriteShapeWithGeometry(&line)?;
        shape.SetStrokeThickness(1.0)?;
        rim.Shapes()?.Append(&shape)?;

        let kids = root.Children()?;
        kids.InsertAtTop(&shadow)?;
        kids.InsertAtTop(&body)?;
        kids.InsertAtTop(&rim)?;
        kids.InsertAtTop(&above)?;
        root.SetIsVisible(false)?;
        Ok(Glass {
            gfx: gfx.clone(),
            root,
            props,
            backdrop,
            veil,
            solid: Cell::new(0),
            tint,
            shadow,
            rim,
            content,
            above,
            anchor: Cell::new((0.0, 0.0)),
            values: RefCell::new([Animated::new(0.0); 5]),
            visible: Cell::new(false),
            pressed: Cell::new(false),
            lifted: Cell::new((0.0, 0.0)),
            fade_until: Cell::new(None),
            frost: RefCell::new(None),
            wings: RefCell::new(vec![]),
            edge: Cell::new(None),
            top_tint: Cell::new(smooth_shapes::color::rgb(0).alpha(0.0)),
            bare: Cell::new(false),
            neck: RefCell::new(None),
            strength: RefCell::new(Animated::new(0.0)),
            tints: Cell::new((smooth_shapes::color::rgb(0).alpha(0.0), smooth_shapes::color::rgb(0).alpha(0.0))),
            whole: Cell::new(false),
        })
    }

    /// Attach the glass to an edge as a notch, with two small inward curves where it meets it; `None` for glass
    /// that floats. The curves are expressions of the same five numbers as the rest, so they follow every spring.
    pub fn notch(&self, edge: Option<(f32, f32)>) -> Result<()> {
        if self.edge.get() == edge {
            return Ok(());
        }
        self.edge.set(edge);
        let (nx, ny) = edge.unwrap_or((0.0, 0.0));
        self.props.InsertScalar(h!("nx"), nx)?;
        self.props.InsertScalar(h!("ny"), ny)?;
        let kids = self.root.Children()?;
        for w in self.wings.borrow_mut().drain(..) {
            kids.Remove(&w.visual)?;
        }
        let Some(e) = edge else { return Ok(()) };
        const GX: &str = "(g.px - g.w * g.ax)";
        const GY: &str = "(g.py - g.h * g.ay)";
        let c = format!("(Min(g.r, Min(g.w, g.h) / 2) * {CURVE})");
        // Where each piece sits, and which corner of it is filled.
        let pieces: [(String, String, (bool, bool)); 2] = match e {
            (_, y) if y < 0.0 => [(format!("{GX} - {c}"), GY.into(), (true, false)), (format!("{GX} + g.w"), GY.into(), (false, false))],
            (_, y) if y > 0.0 => [(format!("{GX} - {c}"), format!("{GY} + g.h - {c}"), (true, true)), (format!("{GX} + g.w"), format!("{GY} + g.h - {c}"), (false, true))],
            (x, _) if x < 0.0 => [(GX.into(), format!("{GY} - {c}"), (false, true)), (GX.into(), format!("{GY} + g.h"), (false, false))],
            _ => [(format!("{GX} + g.w - {c}"), format!("{GY} - {c}"), (true, true)), (format!("{GX} + g.w - {c}"), format!("{GY} + g.h"), (true, false))],
        };
        let comp = &self.gfx.compositor;
        let size = self.rim.Size()?;
        let mut wings = self.wings.borrow_mut();
        for (x, y, corner) in pieces {
            let clip = comp.CreateGeometricClipWithGeometry(&comp.CreatePathGeometryWithPath(&crate::curve::fillet(&self.gfx, corner)?)?)?;
            clip.StartAnimation(h!("Offset"), &self.expr(&HSTRING::from(format!("Vector2({x}, {y})")))?)?;
            clip.StartAnimation(h!("Scale"), &self.expr(&HSTRING::from(format!("Vector2({c}, {c})")))?)?;
            let visual = comp.CreateContainerVisual()?;
            visual.SetSize(size)?;
            visual.SetClip(&clip)?;
            let (back, veil, tint) = (comp.CreateSpriteVisual()?, comp.CreateSpriteVisual()?, comp.CreateSpriteVisual()?);
            for v in [&back, &veil, &tint] {
                v.SetSize(size)?;
                visual.Children()?.InsertAtTop(v)?;
            }
            // The veil turns solid together with the one of the glass.
            let o = comp.CreateExpressionAnimationWithExpression(h!("v.Opacity"))?;
            o.SetReferenceParameter(h!("v"), &self.veil)?;
            veil.StartAnimation(h!("Opacity"), &o)?;
            kids.InsertAbove(&visual, &self.shadow)?;
            wings.push(Wing { visual, back, veil, tint });
        }
        drop(wings);
        self.paint_wings()
    }
    /// The curves wear what the glass wears.
    fn paint_wings(&self) -> Result<()> {
        let c = &self.gfx.compositor;
        for w in self.wings.borrow().iter() {
            if let Ok(b) = self.backdrop.Brush() {
                w.back.SetBrush(&b)?;
            }
            if let Ok(b) = self.veil.Brush() {
                w.veil.SetBrush(&b)?;
            }
            w.tint.SetBrush(&c.CreateColorBrushWithColor(ui_color(self.top_tint.get()))?)?;
            w.back.SetIsVisible(self.backdrop.IsVisible()?)?;
            w.veil.SetIsVisible(self.veil.IsVisible()?)?;
        }
        Ok(())
    }

    /// For glass that lies on other glass. The live backdrop only knows what is behind the window, so
    /// without this the text underneath would shine through. Call it before `style`.
    pub fn over(&self) -> Result<()> {
        let v = self.gfx.compositor.CreateSpriteVisual()?;
        v.StartAnimation(h!("Offset"), &self.expr(h!("Vector3(g.px - g.w * g.ax, g.py - g.h * g.ay, 0)"))?)?;
        v.StartAnimation(h!("Size"), &self.expr(h!("Vector2(g.w, g.h)"))?)?;
        self.backdrop.Parent()?.Children()?.InsertAbove(&v, &self.backdrop)?;
        self.frost.replace(Some(v));
        Ok(())
    }
    /// A formula in which `g` is the shape.
    fn expr(&self, e: &HSTRING) -> Result<ExpressionAnimation> {
        let x = self.gfx.compositor.CreateExpressionAnimationWithExpression(e)?;
        x.SetReferenceParameter(h!("g"), &self.props)?;
        Ok(x)
    }

    pub fn style(&self, s: &GlassStyle, p: &Palette) -> Result<()> {
        let c = &self.gfx.compositor;
        match &s.backdrop {
            Backdrop::Live => {
                if let Ok(behind) = c.CreateHostBackdropBrush() {
                    // Raw blur washes colours out; put some life back.
                    let src: IGraphicsEffectSource = CompositionEffectSourceParameter::Create(h!("behind"))?.cast()?;
                    let src = if s.more_blur > 0.5 { Effect::blur(src, s.more_blur).cast()? } else { src };
                    let fx = Effect::saturation(src, if p.dark { 1.55 } else { 1.35 } * s.saturation);
                    let brush = c.CreateEffectFactory(&fx)?.CreateBrush()?;
                    brush.SetSourceParameter(h!("behind"), &behind)?;
                    self.backdrop.SetBrush(&brush)?;
                } else {
                    self.backdrop.SetBrush(&c.CreateColorBrushWithColor(ui_color(p.solid))?)?;
                }
            }
            Backdrop::Wallpaper(b) | Backdrop::Painted(b) => self.backdrop.SetBrush(b)?,
            Backdrop::Clear => self.backdrop.SetBrush(&c.CreateColorBrushWithColor(windows::UI::Color { A: 0, R: 0, G: 0, B: 0 })?)?,
            Backdrop::Solid => self.backdrop.SetBrush(&c.CreateColorBrushWithColor(ui_color(p.solid))?)?,
        }
        if let Some(f) = &*self.frost.borrow() {
            let live = matches!(s.backdrop, Backdrop::Live);
            if live {
                let src = CompositionEffectSourceParameter::Create(h!("below"))?;
                let brush = c.CreateEffectFactory(&Effect::blur(src.cast::<IGraphicsEffectSource>()?, s.shadow_reach * 0.6))?.CreateBrush()?;
                brush.SetSourceParameter(h!("below"), &c.CreateBackdropBrush()?)?;
                f.SetBrush(&brush)?;
            }
            f.SetIsVisible(live)?;
        }
        // The wallpaper is drawn as if the sprite were the whole screen.
        let expr = |e: &HSTRING| self.expr(e);
        if let Backdrop::Wallpaper(_) = s.backdrop {
            self.backdrop.StopAnimation(h!("Offset"))?;
            self.backdrop.StopAnimation(h!("Size"))?;
            self.backdrop.SetOffset(Vector3::default())?;
            self.backdrop.SetSize(self.rim.Size()?)?;
        } else {
            self.backdrop.StartAnimation(h!("Offset"), &expr(h!("Vector3(g.px - g.w * g.ax, g.py - g.h * g.ay, 0)"))?)?;
            self.backdrop.StartAnimation(h!("Size"), &expr(h!("Vector2(g.w, g.h)"))?)?;
        }
        self.veil.SetBrush(&c.CreateColorBrushWithColor(ui_color(p.solid.alpha(0.94)))?)?;
        // A glass that has turned solid keeps its backdrop hidden.
        self.backdrop.SetIsVisible(self.solid.get() != 2 && !self.bare.get())?;
        let tint = c.CreateLinearGradientBrush()?;
        tint.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        tint.SetEndPoint(Vector2 { X: 0.0, Y: 1.0 })?;
        tint.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(0.0, ui_color(p.tint.0))?)?;
        tint.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(1.0, ui_color(p.tint.1))?)?;
        self.tint.SetBrush(&tint)?;
        self.top_tint.set(p.tint.0);
        self.tints.set(p.tint);
        self.whole.set(matches!(s.backdrop, Backdrop::Wallpaper(_) | Backdrop::Painted(_)));
        self.paint_wings()?;
        self.paint_neck()?;

        let rim = c.CreateLinearGradientBrush()?;
        rim.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        rim.SetEndPoint(Vector2 { X: 0.0, Y: 1.0 })?;
        rim.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(0.0, ui_color(p.rim))?)?;
        rim.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(1.0, ui_color(p.rim.alpha(p.rim.a * 0.3)))?)?;
        self.rim.Shapes()?.GetAt(0)?.cast::<CompositionSpriteShape>()?.SetStrokeBrush(&rim)?;

        self.shadow.SetBrush(&s.shadow)?;
        let r = s.shadow_reach;
        self.shadow.StartAnimation(h!("Offset"), &expr(&HSTRING::from(format!("Vector3(g.px - g.w * g.ax - {r}, g.py - g.h * g.ay - {r} + {}, 0)", (r * 0.18).round())))?)?;
        self.shadow.StartAnimation(h!("Size"), &expr(&HSTRING::from(format!("Vector2(g.w + {}, g.h + {})", r * 2.0, r * 2.0)))?)?;
        // A shape a few pixels thin, such as the island's thin line, casts no shadow: one made for a pill would be a
        // dark cloud under it.
        self.shadow.StartAnimation(h!("Opacity"), &expr(h!("Clamp((Min(g.w, g.h) - 12) / 20, 0, 1)"))?)
    }

    pub fn is_bare(&self) -> bool {
        self.bare.get()
    }
    /// Show only the content, as lettering straight on the wallpaper; or the whole glass again.
    pub fn bare(&self, on: bool) -> Result<()> {
        self.bare.set(on);
        self.backdrop.SetIsVisible(!on && self.solid.get() != 2)?;
        self.tint.SetIsVisible(!on)?;
        self.rim.SetIsVisible(!on)?;
        self.shadow.SetIsVisible(!on)
    }

    pub fn resize_overlay(&self, w: f32, h: f32) -> Result<()> {
        let s = Vector2 { X: w, Y: h };
        self.rim.SetSize(s)?;
        for wg in self.wings.borrow().iter() {
            for v in [&wg.visual.cast::<Visual>()?, &wg.back.cast()?, &wg.veil.cast()?, &wg.tint.cast()?] {
                v.SetSize(s)?;
            }
        }
        self.content.Parent()?.cast::<Visual>()?.SetSize(s)
    }

    /// Tie content of size `w`×`h` to the resting point: while the glass grows from its bottom
    /// edge the content stays on that edge and is only uncovered.
    pub fn pin(&self, v: &ContainerVisual, w: f32, h: f32) -> Result<()> {
        v.SetSize(Vector2 { X: w, Y: h })?;
        let x = self.gfx.compositor.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("Vector3(g.px - {w} * g.ax, g.py - {h} * g.ay, 0)")))?;
        x.SetReferenceParameter(h!("g"), &self.props)?;
        v.StartAnimation(h!("Offset"), &x)
    }

    fn numbers(&self, s: Shape) -> [f32; 5] {
        let (ax, ay) = self.anchor.get();
        [s.rect.x + s.rect.w * ax, s.rect.y + s.rect.h * ay, s.rect.w, s.rect.h, s.radius]
    }

    /// Change the resting point without moving anything.
    pub fn set_anchor(&self, ax: f32, ay: f32) -> Result<()> {
        if self.anchor.get() == (ax, ay) {
            return Ok(());
        }
        let now = Instant::now();
        let shape = self.shape(now);
        self.anchor.set((ax, ay));
        self.props.InsertScalar(h!("ax"), ax)?;
        self.props.InsertScalar(h!("ay"), ay)?;
        self.move_to(shape, None)
    }

    /// Head for a shape. `None` jumps there.
    pub fn move_to(&self, s: Shape, spring: Option<Spring>) -> Result<()> {
        let now = Instant::now();
        let target = self.numbers(s);
        let mut vals = self.values.borrow_mut();
        for (i, a) in vals.iter_mut().enumerate() {
            if a.target() == target[i] && (spring.is_some() || a.settled(now)) {
                continue;
            }
            drive(&self.gfx.compositor, &self.props, NAMES[i], a, target[i], spring, now)?;
        }
        Ok(())
    }
    /// Put what has arrived where it belongs once more. A spring that runs while the screen is off can get stuck on its
    /// way, and nothing tells.
    pub fn settle(&self) -> Result<()> {
        let now = Instant::now();
        for (a, name) in self.values.borrow_mut().iter_mut().zip(NAMES) {
            if a.settled(now) {
                let to = a.target();
                drive(&self.gfx.compositor, &self.props, name, a, to, None, now)?;
            }
        }
        Ok(())
    }
    /// Where it is on screen right now.
    pub fn shape(&self, now: Instant) -> Shape {
        let v = self.values.borrow();
        let [px, py, w, h, r] = [0, 1, 2, 3, 4].map(|i| v[i].value(now));
        let (ax, ay) = self.anchor.get();
        Shape { rect: rect(px - w * ax, py - h * ay, w, h), radius: r }
    }
    pub fn target(&self) -> Shape {
        let v = self.values.borrow();
        let [px, py, w, h, r] = [0, 1, 2, 3, 4].map(|i| v[i].target());
        let (ax, ay) = self.anchor.get();
        Shape { rect: rect(px - w * ax, py - h * ay, w, h), radius: r }
    }
    pub fn settled(&self, now: Instant) -> bool {
        self.values.borrow().iter().all(|v| v.settled(now))
    }
    pub fn visible(&self) -> bool {
        self.visible.get()
    }
    pub fn show(&self) -> Result<()> {
        self.visible.set(true);
        self.fade_until.set(None);
        self.root.SetIsVisible(true)?;
        fade(&self.root, None, 1.0, Duration::ZERO, Duration::ZERO)?;
        scale(&self.root, None, 1.0, None, Duration::ZERO)
    }
    pub fn hide(&self) -> Result<()> {
        self.visible.set(false);
        self.fade_until.set(None);
        self.root.SetIsVisible(false)
    }
    /// Give way a little under the finger.
    pub fn press(&self, down: bool, on: Option<Spring>) -> Result<()> {
        if self.pressed.replace(down) == down {
            return Ok(());
        }
        let r = self.target().rect;
        self.root.SetCenterPoint(Vector3 { X: r.cx(), Y: r.cy(), Z: 0.0 })?;
        scale(&self.root, None, if down { 0.955 } else { 1.0 }, on, Duration::ZERO)
    }
    /// Rise towards the pointer by `dy` pixels; 0 to lie down again.
    pub fn lift(&self, dy: f32, on: Option<Spring>) -> Result<()> {
        self.lift_by(0.0, dy, on)
    }
    /// Move a little away from where it rests, sideways too, for a bar at the left or right.
    pub fn lift_by(&self, dx: f32, dy: f32, on: Option<Spring>) -> Result<()> {
        let was = self.lifted.replace((dx, dy));
        if was == (dx, dy) {
            return Ok(());
        }
        if was.0 != dx {
            go(&self.root, h!("Offset.X"), None, dx, on, Duration::ZERO)?;
        }
        if was.1 != dy {
            go(&self.root, h!("Offset.Y"), None, dy, on, Duration::ZERO)?;
        }
        Ok(())
    }
    /// The point that stays while the glass grows, for expressions about it.
    pub(crate) fn rest(&self, v: &Visual) -> Result<()> {
        let x = self.gfx.compositor.CreateExpressionAnimationWithExpression(h!("Vector3(g.px, g.py, 0)"))?;
        x.SetReferenceParameter(h!("g"), &self.props)?;
        v.StartAnimation(h!("CenterPoint"), &x)
    }
    pub fn anchor(&self) -> (f32, f32) {
        self.anchor.get()
    }
    /// Fade and scale in from the point nearest its owner.
    pub fn pop_in(&self, from: (f32, f32), time: Duration) -> Result<()> {
        self.show()?;
        if time.is_zero() {
            return Ok(());
        }
        self.root.SetCenterPoint(Vector3 { X: from.0, Y: from.1, Z: 0.0 })?;
        fade(&self.root, Some(0.0), 1.0, time, Duration::ZERO)?;
        zoom(&self.root, Some(0.93), 1.0, time)
    }
    pub fn pop_out(&self, time: Duration) -> Result<()> {
        if time.is_zero() || !self.visible() {
            return self.hide();
        }
        self.visible.set(false);
        self.fade_until.set(Some(Instant::now() + time));
        fade(&self.root, None, 0.0, time, Duration::ZERO)?;
        zoom(&self.root, None, 0.96, time)
    }
    /// Turn nearly solid, or back. The veil fades in first and the live backdrop goes only once it is
    /// solid, so nothing flashes; the way back shows the backdrop first. Returns when to call `solid_tick`.
    pub fn solid(&self, on: bool, time: Duration) -> Result<Option<Instant>> {
        let now = self.solid.get();
        if (on && matches!(now, 1 | 2)) || (!on && matches!(now, 0 | 3)) {
            return Ok(None);
        }
        if on {
            self.veil.SetIsVisible(true)?;
            self.wings.borrow().iter().try_for_each(|w| w.veil.SetIsVisible(true))?;
            fade(&self.veil, if now == 0 { Some(0.0) } else { None }, 1.0, time, Duration::ZERO)?;
            self.solid.set(1);
        } else {
            self.backdrop.SetIsVisible(true)?;
            self.wings.borrow().iter().try_for_each(|w| w.back.SetIsVisible(true))?;
            fade(&self.veil, None, 0.0, time, Duration::ZERO)?;
            self.solid.set(3);
        }
        Ok(Some(Instant::now() + time))
    }
    /// Finish turning solid or back.
    pub fn solid_tick(&self) -> Result<()> {
        match self.solid.get() {
            1 => {
                self.backdrop.SetIsVisible(false)?;
                self.wings.borrow().iter().try_for_each(|w| w.back.SetIsVisible(false))?;
                self.solid.set(2);
            }
            3 => {
                self.veil.SetIsVisible(false)?;
                self.wings.borrow().iter().try_for_each(|w| w.veil.SetIsVisible(false))?;
                self.solid.set(0);
            }
            _ => {}
        }
        Ok(())
    }
    /// Build the neck for a drop from `j`, or move it to `j`.
    fn neck(&self, j: Join) -> Result<()> {
        if self.neck.borrow().as_ref().is_some_and(|n| n.side == j.side) {
            let n = self.neck.borrow();
            let k = &n.as_ref().unwrap().k;
            k.InsertScalar(h!("ju"), j.along)?;
            k.InsertScalar(h!("jv"), j.line)?;
            return k.InsertScalar(h!("jn"), j.width);
        }
        if let Some(old) = self.neck.borrow_mut().take() {
            self.root.Children()?.Remove(&old.visual)?;
        }
        let c = &self.gfx.compositor;
        let k = c.CreatePropertySet()?;
        for (n, v) in [(h!("ju"), j.along), (h!("jv"), j.line), (h!("jn"), j.width), (h!("G"), 0.0), (h!("H"), 0.0), (h!("F"), 0.0), (h!("U"), 0.0)] {
            k.InsertScalar(n, v)?;
        }
        let x = |e: &str| -> Result<ExpressionAnimation> {
            let x = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
            x.SetReferenceParameter(h!("g"), &self.props)?;
            x.SetReferenceParameter(h!("k"), &k)?;
            Ok(x)
        };
        const GL: &str = "(g.px - g.w * g.ax)";
        const GT: &str = "(g.py - g.h * g.ay)";
        // The gap between the bar and the panel's near side, and how far the panel reaches along the bar.
        let (gap, lo, hi) = match j.side {
            Side::Bottom => (format!("k.jv - ({GT} + g.h)"), GL.to_string(), format!("{GL} + g.w")),
            Side::Top => (format!("{GT} - k.jv"), GL.to_string(), format!("{GL} + g.w")),
            Side::Left => (format!("{GL} - k.jv"), GT.to_string(), format!("{GT} + g.h")),
            Side::Right => (format!("k.jv - ({GL} + g.w)"), GT.to_string(), format!("{GT} + g.h")),
        };
        // Strong enough to show: below 0.15 the neck has let go.
        let s = "Clamp((g.n - 0.15) / 0.85, 0, 1)";
        let m = "Min(g.r, Min(g.w, g.h) / 2)";
        k.StartAnimation(h!("G"), &x(&format!("Max({gap}, 0)"))?)?;
        // Thin as it stretches, thinner as it lets go, and gone three widths away.
        k.StartAnimation(h!("H"), &x(&format!("k.jn / 2 * Pow({s}, 0.5) * Clamp(1 - k.G / (k.jn * 3), 0, 1)"))?)?;
        k.StartAnimation(h!("F"), &x(&format!("Min(k.G / 2, k.jn * 0.7 * {s})"))?)?;
        // Over the panel, clear of its rounded corners.
        k.StartAnimation(h!("U"), &x(&format!("Max({lo} + {m} + k.jn, Min(k.ju, {hi} - {m} - k.jn))"))?)?;
        // A place across the gap, `u` along the bar and `v` away from it, on the screen.
        let corner_of = |u: &str, v: &str, du: &str, dv: &str| -> (String, String, String, String) {
            match j.side {
                Side::Bottom => (u.into(), format!("k.jv - ({v}) - ({dv})"), du.into(), dv.into()),
                Side::Top => (u.into(), format!("k.jv + ({v})"), du.into(), dv.into()),
                Side::Left => (format!("k.jv + ({v})"), u.into(), dv.into(), du.into()),
                Side::Right => (format!("k.jv - ({v}) - ({dv})"), u.into(), dv.into(), du.into()),
            }
        };
        let place = |u: &str, v: &str, du: &str, dv: &str| -> (String, String) {
            let (x, y, w, h) = corner_of(u, v, du, dv);
            (format!("Vector2({x}, {y})"), format!("Vector2({w}, {h})"))
        };
        // Which corner of a curve's square is filled, from where it is along and across.
        let corner = |u_max: bool, v_max: bool| match j.side {
            Side::Bottom => (u_max, !v_max),
            Side::Top => (u_max, v_max),
            Side::Left => (v_max, u_max),
            Side::Right => (!v_max, u_max),
        };
        let visual = c.CreateContainerVisual()?;
        let size = self.rim.Size()?;
        visual.SetSize(size)?;
        let mut pieces = vec![];
        let mut piece = |clip: CompositionGeometricClip| -> Result<()> {
            let v = c.CreateContainerVisual()?;
            v.SetSize(size)?;
            v.SetClip(&clip)?;
            let (back, tint) = (c.CreateSpriteVisual()?, c.CreateSpriteVisual()?);
            for s in [&back, &tint] {
                v.Children()?.InsertAtTop(s)?;
            }
            visual.Children()?.InsertAtTop(&v)?;
            pieces.push((back, tint));
            Ok(())
        };
        let (bx, by, bw, bh) = corner_of("k.U - k.H - k.F - 2", "-2", "2 * (k.H + k.F) + 4", "k.G + 4");
        let bounds = (x(&format!("Vector3({bx}, {by}, 0)"))?, x(&format!("Vector2({bw}, {bh})"))?);
        // The body reaches a pixel into the bar and the panel, over their rims.
        let body = c.CreateRoundedRectangleGeometry()?;
        let (at, sz) = place("k.U - k.H", "-1", "2 * k.H", "k.G + 2");
        body.StartAnimation(h!("Offset"), &x(&at)?)?;
        body.StartAnimation(h!("Size"), &x(&sz)?)?;
        piece(c.CreateGeometricClipWithGeometry(&body)?)?;
        for (u, v, filled) in [
            ("k.U + k.H", "0", corner(false, false)),
            ("k.U - k.H - k.F", "0", corner(true, false)),
            ("k.U + k.H", "k.G - k.F", corner(false, true)),
            ("k.U - k.H - k.F", "k.G - k.F", corner(true, true)),
        ] {
            let clip = c.CreateGeometricClipWithGeometry(&c.CreatePathGeometryWithPath(&crate::curve::fillet(&self.gfx, filled)?)?)?;
            let (at, _) = place(u, v, "k.F", "k.F");
            clip.StartAnimation(h!("Offset"), &x(&at)?)?;
            clip.StartAnimation(h!("Scale"), &x("Vector2(k.F, k.F)")?)?;
            piece(clip)?;
        }
        // The panel's own rim would cross the neck's mouth: it shows only once the neck has let go.
        self.rim.StartAnimation(h!("Opacity"), &self.expr(h!("Clamp(1 - g.n * 4, 0, 1)"))?)?;
        self.root.Children()?.InsertBelow(&visual, &self.above)?;
        self.neck.replace(Some(Neck { visual, k, side: j.side, pieces, bounds }));
        self.paint_neck()
    }
    /// The neck wears what the glass wears, with the tint of the panel's side towards the bar.
    fn paint_neck(&self) -> Result<()> {
        let n = self.neck.borrow();
        let Some(n) = n.as_ref() else { return Ok(()) };
        let (top, bottom) = self.tints.get();
        let tint = match n.side {
            Side::Bottom => bottom,
            Side::Top => top,
            Side::Left | Side::Right => top.mix(bottom, 0.5),
        };
        let brush = self.gfx.compositor.CreateColorBrushWithColor(ui_color(tint))?;
        let full = self.rim.Size()?;
        for (back, t) in &n.pieces {
            for v in [back, t] {
                if self.whole.get() {
                    v.StopAnimation(h!("Offset"))?;
                    v.StopAnimation(h!("Size"))?;
                    v.SetOffset(Vector3::default())?;
                    v.SetSize(full)?;
                } else {
                    v.StartAnimation(h!("Offset"), &n.bounds.0)?;
                    v.StartAnimation(h!("Size"), &n.bounds.1)?;
                }
            }
            if let Ok(b) = self.backdrop.Brush() {
                back.SetBrush(&b)?;
            }
            back.SetIsVisible(self.backdrop.IsVisible()?)?;
            t.SetBrush(&brush)?;
        }
        Ok(())
    }
    /// Rise out of the bar like a drop (T10): a blob `blob` pixels across on the bar, a neck that stretches and
    /// lets go, then the panel settles where `move_to` last sent it. The content shows once the shape is there,
    /// though the panel can be used at once. `fresh`: from nothing; otherwise it was on its way out and turns
    /// round where it is, and the caller sends the shape back with `move_to`.
    pub fn drop_in(&self, j: Join, blob: f32, fresh: bool, shape: Option<Spring>, neck: Option<Spring>, time: Duration) -> Result<()> {
        let to = self.target();
        self.neck(j)?;
        self.visible.set(true);
        self.fade_until.set(None);
        self.root.SetIsVisible(true)?;
        scale(&self.root, None, 1.0, None, Duration::ZERO)?;
        let now = Instant::now();
        if fresh {
            self.move_to(self.blob(j, blob), None)?;
            drive(&self.gfx.compositor, &self.props, h!("n"), &mut self.strength.borrow_mut(), 1.0, None, now)?;
            fade(&self.root, Some(0.0), 1.0, time.mul_f32(0.25), Duration::ZERO)?;
            for v in [&self.content, &self.above] {
                fade(v, Some(0.0), 1.0, time.mul_f32(0.6), time.mul_f32(0.45))?;
            }
        } else {
            fade(&self.root, None, 1.0, time.mul_f32(0.25), Duration::ZERO)?;
            for v in [&self.content, &self.above] {
                fade(v, None, 1.0, time.mul_f32(0.5), Duration::ZERO)?;
            }
        }
        if fresh {
            self.move_to(to, shape)?;
        }
        drive(&self.gfx.compositor, &self.props, h!("n"), &mut self.strength.borrow_mut(), 0.0, neck, now)
    }
    /// Be pulled back into the bar: the neck forms again, the content goes first, the blob last. Ends hidden after
    /// `time`, unless `drop_in` comes first.
    pub fn drop_out(&self, j: Join, blob: f32, shape: Option<Spring>, neck: Option<Spring>, time: Duration) -> Result<()> {
        if time.is_zero() || !self.visible() {
            return self.hide();
        }
        self.neck(j)?;
        self.visible.set(false);
        self.fade_until.set(Some(Instant::now() + time));
        for v in [&self.content, &self.above] {
            fade(v, None, 0.0, time.mul_f32(0.3), Duration::ZERO)?;
        }
        fade(&self.root, None, 0.0, time.mul_f32(0.35), time.mul_f32(0.65))?;
        drive(&self.gfx.compositor, &self.props, h!("n"), &mut self.strength.borrow_mut(), 1.0, neck, Instant::now())?;
        self.move_to(self.blob(j, blob), shape)
    }
    /// The small round blob on the bar a drop starts from and ends in.
    fn blob(&self, j: Join, d: f32) -> Shape {
        let r = match j.side {
            Side::Bottom => rect(j.along - d / 2.0, j.line - d, d, d),
            Side::Top => rect(j.along - d / 2.0, j.line, d, d),
            Side::Left => rect(j.line, j.along - d / 2.0, d, d),
            Side::Right => rect(j.line - d, j.along - d / 2.0, d, d),
        };
        Shape { rect: r, radius: d / 2.0 }
    }
    /// Whether this glass is a drop on its way back into the bar.
    pub fn draining(&self) -> bool {
        self.leaving() && self.neck.borrow().is_some()
    }
    /// On its way out, but still to be seen.
    pub fn leaving(&self) -> bool {
        self.fade_until.get().is_some()
    }
    /// Finish a `pop_out`. Returns when to call again.
    pub fn tick(&self, now: Instant) -> Result<Option<Instant>> {
        match self.fade_until.get() {
            Some(t) if now >= t => self.hide().map(|_| None),
            other => Ok(other),
        }
    }
}

/// Run one number on a spring in the compositor, starting from where it is and how fast it moves.
pub fn drive(c: &Compositor, props: &CompositionPropertySet, name: &HSTRING, a: &mut Animated, target: f32, spring: Option<Spring>, now: Instant) -> Result<()> {
    let from = a.value(now);
    let v = a.go(now, target, spring);
    match spring {
        Some(s) if !a.settled(now) => {
            let x = c.CreateSpringScalarAnimation()?;
            x.SetDampingRatio(s.zeta)?;
            x.SetPeriod(span(s.period()))?;
            x.SetInitialValue(&single(from)?)?;
            x.SetInitialVelocity(v)?;
            x.SetFinalValue(&single(target)?)?;
            props.StartAnimation(name, &x)
        }
        _ => {
            props.InsertScalar(name, target)?;
            put(props, name, target)
        }
    }
}

pub fn fade(v: &impl Interface, from: Option<f32>, to: f32, time: Duration, delay: Duration) -> Result<()> {
    let v: Visual = v.cast()?;
    if time.is_zero() {
        v.SetOpacity(to)?;
        return put(&v, h!("Opacity"), to);
    }
    let c = v.Compositor()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    if let Some(f) = from {
        a.InsertKeyFrame(0.0, f)?;
    }
    a.InsertKeyFrameWithEasingFunction(1.0, to, &ease(&c)?)?;
    a.SetDuration(span(time))?;
    if !delay.is_zero() {
        a.SetDelayTime(span(delay))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
    }
    v.StartAnimation(h!("Opacity"), &a)
}

/// Both sides of a visual's size, each animated on its own: other movements touch only one of them.
const SIDES: [&HSTRING; 2] = [h!("Scale.X"), h!("Scale.Y")];

pub fn zoom(v: &impl Interface, from: Option<f32>, to: f32, time: Duration) -> Result<()> {
    let v: Visual = v.cast()?;
    let c = v.Compositor()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    if let Some(f) = from {
        a.InsertKeyFrame(0.0, f)?;
    }
    a.InsertKeyFrameWithEasingFunction(1.0, to, &ease(&c)?)?;
    a.SetDuration(span(time.max(Duration::from_millis(1))))?;
    SIDES.iter().try_for_each(|n| v.StartAnimation(n, &a))
}

/// Set one number of something that may be moving, at once. An animation surely takes the place of
/// the one before. A value set after stopping that one can get lost, because the compositor skips
/// what it believes to be there already and does not know where the animation has got to.
pub fn put(o: &impl Interface, name: &HSTRING, v: f32) -> Result<()> {
    let o: CompositionObject = o.cast()?;
    let a = o.Compositor()?.CreateScalarKeyFrameAnimation()?;
    a.InsertKeyFrame(0.0, v)?;
    a.InsertKeyFrame(1.0, v)?;
    a.SetDuration(span(Duration::from_millis(1)))?;
    o.StartAnimation(name, &a)
}

/// Send one number of something to a value: on a spring that starts from where it is, as fast as it
/// moves, or from `from`; without a spring at once. It sets out `after` a while.
pub fn go(o: &impl Interface, name: &HSTRING, from: Option<f32>, to: f32, on: Option<Spring>, after: Duration) -> Result<()> {
    let o: CompositionObject = o.cast()?;
    let c = o.Compositor()?;
    // A spring without a way to go would not even start, and leave everything as it is.
    let Some(s) = on.filter(|_| from != Some(to)) else {
        return put(&o, name, to);
    };
    let a = c.CreateSpringScalarAnimation()?;
    a.SetDampingRatio(s.zeta)?;
    a.SetPeriod(span(s.period()))?;
    a.SetFinalValue(&single(to)?)?;
    if let Some(f) = from {
        a.SetInitialValue(&single(f)?)?;
    }
    if !after.is_zero() {
        a.SetDelayTime(span(after))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
    }
    o.StartAnimation(name, &a)
}
pub fn scale(v: &impl Interface, from: Option<f32>, to: f32, on: Option<Spring>, after: Duration) -> Result<()> {
    SIDES.iter().try_for_each(|n| go(v, n, from, to, on, after))
}

/// Quick start, long soft landing.
pub fn ease(c: &Compositor) -> Result<CubicBezierEasingFunction> {
    c.CreateCubicBezierEasingFunction(Vector2 { X: 0.16, Y: 1.0 }, Vector2 { X: 0.3, Y: 1.0 })
}
