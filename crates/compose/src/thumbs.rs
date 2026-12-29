//! Live pictures of other windows, drawn by the window manager on top of everything else in ours.
//!
//! A picture can also be turned and leaned in perspective, and moved there by the compositor on a spring: the window
//! switcher's ring, fan and flip. The window manager keeps such a picture live whatever its transform.
use smooth_motion::{Animated, Spring};
use smooth_shapes::{rect, Rect};
use std::ffi::c_void;
use std::time::Instant;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::*;
use windows_numerics::{Matrix3x2, Matrix4x4};

type Shared = unsafe extern "system" fn(HWND, HWND, u32, *const DWM_THUMBNAIL_PROPERTIES, *mut c_void, *mut *mut c_void, *mut isize) -> HRESULT;

/// Not in the documentation, but what the system's own window switcher is made of. Without it
/// the pictures still work, only their corners are square and they cannot be turned.
fn shared() -> Option<Shared> {
    unsafe {
        let f = GetProcAddress(GetModuleHandleW(w!("dwmapi.dll")).ok()?, PCSTR(147 as _))?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, Shared>(f))
    }
}

/// How a picture stands: turned round its upright axis and leaned in the screen's plane (radians), seen from `lens`
/// pixels away, and how clear it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tilt {
    pub turn: f32,
    pub lean: f32,
    pub lens: f32,
    pub fade: f32,
}

impl Tilt {
    pub const FLAT: Tilt = Tilt { turn: 0.0, lean: 0.0, lens: 1000.0, fade: 1.0 };
}

impl Default for Tilt {
    fn default() -> Self {
        Tilt::FLAT
    }
}

/// One window's picture: fitted inside `at`, in pixels of our window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thumb {
    pub source: isize,
    pub at: Rect,
    pub tilt: Tilt,
}

struct Tree {
    dev: IDCompositionDesktopDevice,
    /// The pictures, back to front.
    host: IDCompositionVisual2,
    /// A window pouring into the bar, above the pictures.
    pours: IDCompositionVisual2,
    _target: IDCompositionTarget,
}

impl Tree {
    /// Is the graphics device behind it still there? A driver update, a crash or sleep takes it away.
    fn valid(&self) -> bool {
        // SAFETY: a plain question to our own device.
        unsafe { self.dev.cast::<IDCompositionDevice>().is_ok_and(|d| d.CheckDeviceState().is_ok_and(|ok| ok.as_bool())) }
    }
}

/// What to do after the pictures were handed over.
#[derive(Debug, PartialEq)]
enum Next {
    Done,
    /// The device was lost: a new one, and once more.
    Again,
    /// It fails with a new one too: pictures without round corners need none.
    Plain,
}

fn after_commit(ok: bool, again: bool) -> Next {
    match (ok, again) {
        (true, _) => Next::Done,
        (false, false) => Next::Again,
        (false, true) => Next::Plain,
    }
}

pub struct Thumbs {
    win: HWND,
    tree: Option<Tree>,
    shown: Vec<Pic>,
    /// The thumbnails of a pour that is playing.
    poured: Vec<isize>,
}

/// Which way the bar is from the window that pours into it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Towards {
    Down,
    Up,
    Left,
    Right,
}

struct Pic {
    source: isize,
    /// The place it was given, and the part of it that it fills.
    at: Rect,
    fills: Rect,
    k: f32,
    id: isize,
    /// Only with rounded corners.
    page: Option<IDCompositionVisual2>,
    /// The size of the window's picture, in its own pixels.
    size: (f32, f32),
    /// Set once it has been turned or moved on a spring.
    moving: Option<Box<Moving>>,
}

/// The parts of a transform the compositor moves, and where each one is heading.
struct Moving {
    /// Middle x, middle y, scale, lean, turn, clearness.
    now: [Animated; 6],
    /// The perspective's distance, set at once.
    far: f32,
    scale: IDCompositionScaleTransform3D,
    lean: IDCompositionRotateTransform3D,
    turn: IDCompositionRotateTransform3D,
    lens: IDCompositionMatrixTransform3D,
    place: IDCompositionTranslateTransform3D,
}

impl Thumbs {
    pub fn new(win: isize) -> Thumbs {
        Thumbs { win: HWND(win as _), tree: None, shown: vec![], poured: vec![] }
    }
    /// Is the device the pictures are made with still there, if there is one?
    pub fn healthy(&self) -> bool {
        self.tree.as_ref().is_none_or(Tree::valid)
    }
    /// Forget the device: the next picture makes a new one.
    pub fn recover(&mut self) {
        self.clear();
        self.poured_now();
        self.tree = None;
    }
    fn tree(&mut self) -> Option<&Tree> {
        if self.tree.is_none() {
            self.tree = unsafe {
                (|| -> Result<Tree> {
                    let dev: IDCompositionDesktopDevice = DCompositionCreateDevice2(None)?;
                    let _target = dev.CreateTargetForHwnd(self.win, true)?;
                    let root = dev.CreateVisual()?;
                    let (host, pours) = (dev.CreateVisual()?, dev.CreateVisual()?);
                    root.AddVisual(&host, false, None)?;
                    root.AddVisual(&pours, true, &host)?;
                    _target.SetRoot(&root)?;
                    Ok(Tree { dev, host, pours, _target })
                })()
                .ok()
            };
        }
        self.tree.as_ref()
    }
    /// Show exactly these windows, back to front, each fitted inside its place in pixels of our window. With a spring,
    /// a picture that was already shown travels to its new place instead of jumping, and the compositor plays it; a
    /// new one appears in place.
    pub fn arrange(&mut self, list: &[Thumb], radius: f32, spring: Option<Spring>) {
        if !self.healthy() {
            self.recover();
        }
        let mut next = after_commit(self.apply(list, radius, spring, true), false);
        if next == Next::Again {
            self.recover();
            next = after_commit(self.apply(list, radius, None, true), true);
        }
        if next == Next::Plain {
            self.recover();
            self.apply(list, radius, None, false);
        }
    }
    /// Says whether the device took it.
    fn apply(&mut self, list: &[Thumb], radius: f32, spring: Option<Spring>, round: bool) -> bool {
        let same_order = self.shown.len() == list.len() && self.shown.iter().zip(list).all(|(a, b)| a.source == b.source);
        if same_order && self.shown.iter().zip(list).all(|(a, b)| a.at == b.at && a.tilt() == b.tilt) {
            return true;
        }
        let springy = spring.is_some() || list.iter().any(|s| s.tilt != Tilt::FLAT);
        let now = Instant::now();
        let mut old = std::mem::take(&mut self.shown);
        for s in list {
            // Starting over makes it blink, so one that has only moved is moved. Rounding to whole
            // pixels may have changed its size by one. Turned ones change size as they travel.
            let same = |p: &Pic| p.source == s.source && (springy && p.page.is_some() || (p.at.w - s.at.w).abs() < 1.5 && (p.at.h - s.at.h).abs() < 1.5);
            let pic = match old.iter().position(same) {
                Some(i) => {
                    let p = old.remove(i);
                    Some(if springy { self.turned(p, s, spring, now) } else { p.moved(s.at) })
                }
                None => self.add(s.source, s.at, radius, round).map(|p| if s.tilt != Tilt::FLAT { self.turned(p, s, None, now) } else { p }),
            };
            self.shown.extend(pic);
        }
        for p in old {
            self.drop_pic(p);
        }
        if let Some(t) = &self.tree {
            unsafe {
                if !same_order {
                    // Back to front, as given.
                    let _ = t.host.RemoveAllVisuals();
                    for v in self.shown.iter().filter_map(|p| p.page.as_ref()) {
                        let _ = t.host.AddVisual(v, false, None);
                    }
                }
                return t.dev.Commit().is_ok();
            }
        }
        true
    }
    pub fn clear(&mut self) {
        if self.shown.is_empty() {
            return;
        }
        for p in std::mem::take(&mut self.shown) {
            self.drop_pic(p);
        }
        // SAFETY: our own device.
        if self.tree.as_ref().is_some_and(|t| unsafe { t.dev.Commit() }.is_err()) {
            self.tree = None;
        }
    }
    /// Pour the window `source`, seen at `seen` with the part of it that is seen starting `inset` into its whole
    /// picture, into the button at `to`; all in pixels of our window. The compositor plays it in about 0.45 s; call
    /// `poured` after that. Returns how many strips it is made of, 0 when it could not start.
    pub fn pour(&mut self, source: isize, seen: Rect, inset: (f32, f32), to: Rect, towards: Towards) -> usize {
        self.poured_now();
        if !self.healthy() {
            self.recover();
        }
        let (Some(f), Some(t)) = (shared(), self.tree()) else { return 0 };
        let (dev, pours) = (t.dev.clone(), t.pours.clone());
        let win = self.win;
        let area = |r: Rect| smooth_motion::pour::Area { x: r.x, y: r.y, w: r.w, h: r.h };
        let plan = smooth_motion::pour::plan(area(seen), area(to), towards == Towards::Up || towards == Towards::Left, matches!(towards, Towards::Left | Towards::Right));
        // SAFETY: COM calls on this thread's device and the visuals it makes; the thumbnails are registered for our
        // own window and unregistered in `poured`.
        let r = unsafe {
            (|| -> Result<()> {
                let dev2: IDCompositionDevice2 = dev.cast()?;
                for s in &plan.strips {
                    let src = RECT {
                        left: (inset.0 + s.source.x) as i32,
                        top: (inset.1 + s.source.y) as i32,
                        right: (inset.0 + s.source.x + s.source.w) as i32,
                        bottom: (inset.1 + s.source.y + s.source.h) as i32,
                    };
                    let p = DWM_THUMBNAIL_PROPERTIES {
                        dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | 0x400_0000,
                        rcDestination: RECT { left: 0, top: 0, right: s.source.w as i32, bottom: s.source.h as i32 },
                        rcSource: src,
                        opacity: 255,
                        fVisible: true.into(),
                        ..Default::default()
                    };
                    let (mut v, mut id) = (std::ptr::null_mut(), 0isize);
                    f(win, HWND(source as _), 2, &p, dev.as_raw(), &mut v, &mut id).ok()?;
                    self.poured.push(id);
                    if v.is_null() {
                        continue;
                    }
                    let v: IDCompositionVisual2 = IUnknown::from_raw(v).cast()?;
                    let strip = dev.CreateVisual()?;
                    strip.AddVisual(&v, false, None)?;
                    let play = |p: &smooth_motion::pour::Path| -> Result<IDCompositionAnimation> {
                        let a = dev2.CreateAnimation()?;
                        for (at, c) in &p.pieces {
                            a.AddCubic(*at as f64, c[0], c[1], c[2], c[3])?;
                        }
                        a.End(p.end as f64, p.last)?;
                        Ok(a)
                    };
                    let scale = dev.CreateScaleTransform()?;
                    scale.SetCenterX2(s.source.w / 2.0)?;
                    scale.SetCenterY2(s.source.h / 2.0)?;
                    if plan.columns {
                        scale.SetScaleY(&play(&s.squeeze)?)?;
                    } else {
                        scale.SetScaleX(&play(&s.squeeze)?)?;
                    }
                    strip.SetTransform(&scale)?;
                    strip.SetOffsetX(&play(&s.x)?)?;
                    strip.SetOffsetY(&play(&s.y)?)?;
                    let fx = dev.CreateEffectGroup()?;
                    fx.SetOpacity(&play(&s.clear)?)?;
                    strip.SetEffect(&fx)?;
                    pours.AddVisual(&strip, false, None)?;
                }
                dev.Commit()
            })()
        };
        if r.is_err() {
            self.poured_now();
            return 0;
        }
        plan.strips.len()
    }
    /// How many thumbnails a pour still holds.
    pub fn pouring(&self) -> usize {
        self.poured.len()
    }
    /// Take away what a pour left behind.
    pub fn poured(&mut self) {
        self.poured_now();
    }
    fn poured_now(&mut self) {
        if self.poured.is_empty() {
            return;
        }
        // SAFETY: thumbnails we registered, and visuals of our own tree.
        unsafe {
            for id in self.poured.drain(..) {
                let _ = DwmUnregisterThumbnail(id);
            }
            if let Some(t) = &self.tree {
                let _ = t.pours.RemoveAllVisuals();
                let _ = t.dev.Commit();
            }
        }
    }
    /// How many pictures are shown.
    pub fn count(&self) -> usize {
        self.shown.len()
    }
    /// Whether exactly these windows are shown already, in any order and place.
    pub fn showing(&self, list: impl Iterator<Item = isize>) -> bool {
        let mut a: Vec<isize> = self.shown.iter().map(|p| p.source).collect();
        let mut b: Vec<isize> = list.collect();
        a.sort_unstable();
        b.sort_unstable();
        !a.is_empty() && a == b
    }
    fn drop_pic(&self, p: Pic) {
        unsafe {
            let _ = DwmUnregisterThumbnail(p.id);
            if let (Some(v), Some(t)) = (p.page, &self.tree) {
                let _ = t.host.RemoveVisual(&v);
            }
        }
    }
    fn add(&mut self, src: isize, at: Rect, radius: f32, round: bool) -> Option<Pic> {
        let win = self.win;
        let source = HWND(src as _);
        unsafe {
            let plain = DwmRegisterThumbnail(win, source).ok()?;
            let size = DwmQueryThumbnailSourceSize(plain).unwrap_or_default();
            if size.cx <= 0 || size.cy <= 0 {
                let _ = DwmUnregisterThumbnail(plain);
                return None;
            }
            let (w, h) = (size.cx as f32, size.cy as f32);
            let k = (at.w / w).min(at.h / h).min(1.0);
            let q = at.center((w * k).round(), (h * k).round());
            let q = rect(q.x.round(), q.y.round(), q.w, q.h);
            let whole = RECT { left: 0, top: 0, right: size.cx, bottom: size.cy };
            if let (true, Some(f), Some(t)) = (round, shared(), if round { self.tree() } else { None }) {
                const ENABLE_3D: u32 = 0x400_0000;
                let p = DWM_THUMBNAIL_PROPERTIES {
                    dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | ENABLE_3D,
                    rcDestination: whole,
                    rcSource: whole,
                    opacity: 255,
                    fVisible: true.into(),
                    ..Default::default()
                };
                let (mut v, mut id) = (std::ptr::null_mut(), 0isize);
                if f(win, source, 2, &p, t.dev.as_raw(), &mut v, &mut id).is_ok() && !v.is_null() {
                    let v = IUnknown::from_raw(v);
                    if let Ok(page) = place(t, &v, q, k, (w, h), radius) {
                        let _ = DwmUnregisterThumbnail(plain);
                        return Some(Pic { source: src, at, fills: q, k, id, page: Some(page), size: (w, h), moving: None });
                    }
                    let _ = DwmUnregisterThumbnail(id);
                }
            }
            let p = Pic { source: src, at, fills: q, k, id: plain, page: None, size: (w, h), moving: None };
            p.put();
            Some(p)
        }
    }
    /// Turn, lean and move a picture to `s`, on the spring if there is one.
    fn turned(&self, mut p: Pic, s: &Thumb, spring: Option<Spring>, now: Instant) -> Pic {
        let (Some(page), Some(t)) = (p.page.clone(), &self.tree) else {
            return p.moved(s.at);
        };
        let (w, h) = p.size;
        let k = (s.at.w / w).min(s.at.h / h).min(1.0);
        let goal = [s.at.cx(), s.at.cy(), k, s.tilt.lean.to_degrees(), s.tilt.turn.to_degrees(), s.tilt.fade];
        // SAFETY: COM calls on the device, the picture's own visual and transforms made here, all of this thread.
        let r = unsafe {
            (|| -> Result<()> {
                if p.moving.is_none() {
                    // From where it stands now.
                    let from = [p.fills.cx(), p.fills.cy(), p.k, 0.0, 0.0, 1.0];
                    p.moving = Some(Box::new(Moving::new(&t.dev, &page, (w, h), from)?));
                }
                let m = p.moving.as_mut().unwrap();
                let dev: IDCompositionDevice2 = t.dev.cast()?;
                let mut go = |i: usize| -> Result<Option<IDCompositionAnimation>> {
                    let v0 = m.now[i].go(now, goal[i], spring);
                    if m.now[i].settled(now) {
                        return Ok(None);
                    }
                    let from = m.now[i].value(now);
                    curve(&dev, from, v0, goal[i], m.now[i].spring).map(Some)
                };
                let anims: Vec<Option<IDCompositionAnimation>> = (0..6).map(&mut go).collect::<Result<_>>()?;
                let set = |a: &Option<IDCompositionAnimation>, i: usize, f: &dyn Fn(&IDCompositionAnimation) -> Result<()>, g: &dyn Fn(f32) -> Result<()>| match a {
                    Some(a) => f(a),
                    None => g(goal[i]),
                };
                set(&anims[0], 0, &|a| m.place.SetOffsetX(a), &|v| m.place.SetOffsetX2(v))?;
                set(&anims[1], 1, &|a| m.place.SetOffsetY(a), &|v| m.place.SetOffsetY2(v))?;
                set(&anims[2], 2, &|a| m.scale.SetScaleX(a).and(m.scale.SetScaleY(a)), &|v| m.scale.SetScaleX2(v).and(m.scale.SetScaleY2(v)))?;
                set(&anims[3], 3, &|a| m.lean.SetAngle(a), &|v| m.lean.SetAngle2(v))?;
                set(&anims[4], 4, &|a| m.turn.SetAngle(a), &|v| m.turn.SetAngle2(v))?;
                let page3: IDCompositionVisual3 = page.cast()?;
                set(&anims[5], 5, &|a| page3.SetOpacity(a), &|v| page3.SetOpacity2(v))?;
                m.far = s.tilt.lens.max(1.0);
                m.lens.SetMatrix(&lens(m.far))?;
                Ok(())
            })()
        };
        if r.is_err() {
            return p.moved(s.at);
        }
        p.k = k;
        p.at = s.at;
        p.fills = s.at.center(w * k, h * k);
        p
    }
}

impl Pic {
    fn moved(mut self, at: Rect) -> Pic {
        if self.moving.take().is_some() {
            // Flat again: the plain transform below takes the place of the turned one.
            self.fills = at.center(self.size.0 * self.k, self.size.1 * self.k);
            self.fills = rect(self.fills.x.round(), self.fills.y.round(), self.fills.w, self.fills.h);
            self.at = at;
        }
        self.fills = self.fills.offset(at.x - self.at.x, at.y - self.at.y);
        self.at = at;
        self.put();
        self
    }
    fn put(&self) {
        let q = self.fills;
        unsafe {
            let _ = match &self.page {
                Some(v) => v.SetTransform2(&Matrix3x2 { M11: self.k, M12: 0.0, M21: 0.0, M22: self.k, M31: q.x, M32: q.y }),
                None => {
                    let to = RECT { left: q.x as i32, top: q.y as i32, right: q.right() as i32, bottom: q.bottom() as i32 };
                    let p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION, rcDestination: to, fVisible: true.into(), ..Default::default() };
                    DwmUpdateThumbnailProperties(self.id, &p)
                }
            };
        }
    }
    /// Where it was last sent, to compare with a new one.
    fn tilt(&self) -> Tilt {
        match &self.moving {
            Some(m) => Tilt { lean: m.now[3].target().to_radians(), turn: m.now[4].target().to_radians(), fade: m.now[5].target(), lens: m.far },
            None => Tilt::FLAT,
        }
    }
}

impl Moving {
    /// Middle of the picture to the origin, scale, lean, turn, perspective, then to its place.
    fn new(dev: &IDCompositionDesktopDevice, page: &IDCompositionVisual2, (w, h): (f32, f32), from: [f32; 6]) -> Result<Moving> {
        // SAFETY: COM calls that make transforms on this thread's device and give them to a visual of the same device.
        unsafe {
            let centre = dev.CreateTranslateTransform3D()?;
            centre.SetOffsetX2(-w / 2.0)?;
            centre.SetOffsetY2(-h / 2.0)?;
            let scale = dev.CreateScaleTransform3D()?;
            scale.SetScaleX2(from[2])?;
            scale.SetScaleY2(from[2])?;
            let lean = dev.CreateRotateTransform3D()?;
            lean.SetAxisX2(0.0)?;
            lean.SetAxisY2(0.0)?;
            lean.SetAxisZ2(1.0)?;
            lean.SetAngle2(from[3])?;
            let turn = dev.CreateRotateTransform3D()?;
            turn.SetAxisX2(0.0)?;
            turn.SetAxisY2(1.0)?;
            turn.SetAxisZ2(0.0)?;
            turn.SetAngle2(from[4])?;
            let lens_t = dev.CreateMatrixTransform3D()?;
            lens_t.SetMatrix(&lens(1000.0))?;
            let place = dev.CreateTranslateTransform3D()?;
            place.SetOffsetX2(from[0])?;
            place.SetOffsetY2(from[1])?;
            let parts: [Option<IDCompositionTransform3D>; 6] = [Some(centre.cast()?), Some(scale.cast()?), Some(lean.cast()?), Some(turn.cast()?), Some(lens_t.cast()?), Some(place.cast()?)];
            let group = dev.cast::<IDCompositionDevice2>()?.CreateTransform3DGroup(&parts)?;
            page.cast::<IDCompositionVisual3>()?.SetTransform(&group)?;
            let now = from.map(Animated::new);
            Ok(Moving { now, far: 1000.0, scale, lean, turn, lens: lens_t, place })
        }
    }
}

/// Where the corners of a picture of `size` end up when it is fitted in `at` and stands as `tilt`: the same steps as
/// the compositor's transform, for still pictures of a view. Top left, top right, bottom right, bottom left.
pub fn corners(at: Rect, tilt: Tilt, size: (f32, f32)) -> [(f32, f32); 4] {
    let k = (at.w / size.0).min(at.h / size.1).min(1.0);
    let (hw, hh) = (size.0 * k / 2.0, size.1 * k / 2.0);
    let (ls, lc) = tilt.lean.sin_cos();
    let (ts, tc) = tilt.turn.sin_cos();
    [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)].map(|(x, y)| {
        let (x, y) = (x * lc - y * ls, x * ls + y * lc);
        let w = 1.0 + x * ts / tilt.lens.max(1.0);
        (at.cx() + x * tc / w, at.cy() + y / w)
    })
}

/// Perspective seen from `d` pixels in front of the middle.
fn lens(d: f32) -> Matrix4x4 {
    Matrix4x4 { M11: 1.0, M12: 0.0, M13: 0.0, M14: 0.0, M21: 0.0, M22: 1.0, M23: 0.0, M24: 0.0, M31: 0.0, M32: 0.0, M33: 1.0, M34: -1.0 / d, M41: 0.0, M42: 0.0, M43: 0.0, M44: 1.0 }
}

/// The spring from `from` (moving at `v0`) to `to`, as joined cubic pieces the compositor plays by itself.
fn curve(dev: &IDCompositionDevice2, from: f32, v0: f32, to: f32, spring: Spring) -> Result<IDCompositionAnimation> {
    const PIECES: usize = 12;
    let end = spring.settle(0.0005).clamp(0.05, 2.0);
    let dt = end / PIECES as f32;
    // SAFETY: an animation made and filled here; the segments are added in increasing time as required.
    unsafe {
        let a = dev.CreateAnimation()?;
        for i in 0..PIECES {
            let t0 = i as f32 * dt;
            let (x0, u0) = spring.sample(from, v0, to, t0);
            let (x1, u1) = spring.sample(from, v0, to, t0 + dt);
            // Hermite: the piece matches the spring's place and speed at both ends.
            let c2 = 3.0 * (x1 - x0) / (dt * dt) - (2.0 * u0 + u1) / dt;
            let c3 = 2.0 * (x0 - x1) / (dt * dt * dt) + (u0 + u1) / (dt * dt);
            a.AddCubic(t0 as f64, x0, u0, c2, c3)?;
        }
        a.End(end as f64, to)?;
        Ok(a)
    }
}

fn place(t: &Tree, v: &IUnknown, at: Rect, k: f32, size: (f32, f32), radius: f32) -> Result<IDCompositionVisual2> {
    unsafe {
        let v: IDCompositionVisual2 = v.cast()?;
        let clip = t.dev.CreateRectangleClip()?;
        clip.SetLeft2(0.0)?;
        clip.SetTop2(0.0)?;
        clip.SetRight2(size.0)?;
        clip.SetBottom2(size.1)?;
        let q = radius / k;
        clip.SetTopLeftRadiusX2(q)?;
        clip.SetTopLeftRadiusY2(q)?;
        clip.SetTopRightRadiusX2(q)?;
        clip.SetTopRightRadiusY2(q)?;
        clip.SetBottomLeftRadiusX2(q)?;
        clip.SetBottomLeftRadiusY2(q)?;
        clip.SetBottomRightRadiusX2(q)?;
        clip.SetBottomRightRadiusY2(q)?;
        let page = t.dev.CreateVisual()?;
        page.SetTransform2(&Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: at.x, M32: at.y })?;
        page.SetClip(&clip)?;
        page.AddVisual(&v, false, None)?;
        t.host.AddVisual(&page, false, None)?;
        Ok(page)
    }
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        self.poured_now();
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lost_device_is_made_anew_once() {
        assert_eq!(after_commit(true, false), Next::Done);
        assert_eq!(after_commit(true, true), Next::Done);
        assert_eq!(after_commit(false, false), Next::Again);
        assert_eq!(after_commit(false, true), Next::Plain);
    }
}
