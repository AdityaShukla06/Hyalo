//! The three animals of the resting island (A4), drawn by us from circles and soft shapes. Each picture is
//! `SIZE` units; the compositor shows them one at a time (see `smooth_core::pet`).
use crate::ui::Ui;
use smooth_compose::{Align, Painter};
use smooth_core::color::{rgb, Color};
use smooth_core::config::PetKind;
use smooth_core::pet::{pose_of, Pose};
use smooth_core::{rect, Rect};

/// One picture, in units of the interface.
pub const SIZE: (f32, f32) = (28.0, 24.0);

const INK: Color = rgb(0x2a2420);

/// Draws in a picture's own 28×24 space, turned round when the animal faces left.
struct Pen<'a, 'p> {
    p: &'a Painter<'p>,
    r: Rect,
    left: bool,
}
impl Pen<'_, '_> {
    fn x(&self, x: f32) -> f32 {
        self.r.x + if self.left { SIZE.0 - x } else { x }
    }
    fn round(&self, x: f32, y: f32, w: f32, h: f32, col: Color) {
        let x0 = if self.left { SIZE.0 - x - w } else { x };
        self.p.fill(rect(self.r.x + x0, self.r.y + y, w, h), w.min(h) / 2.0, col);
    }
    fn dot(&self, x: f32, y: f32, radius: f32, col: Color) {
        self.p.circle(self.x(x), self.r.y + y, radius, col);
    }
    /// An eye: open, shut (a short line) or happy (an arc).
    fn eye(&self, x: f32, y: f32, pose: Pose) {
        match pose {
            Pose::Blink | Pose::Sleep => self.round(x - 1.2, y - 0.3, 2.4, 0.8, INK),
            Pose::Happy => self.p.arc(self.x(x), self.r.y + y + 0.7, 1.2, 0.8, 0.8, 1.2, INK),
            _ => self.dot(x, y, 1.1, INK),
        }
    }
    /// A soft triangle of side 4 at `x`, `y`, filled towards `corner` (see `Painter::fillet`).
    fn ear(&self, x: f32, y: f32, corner: (bool, bool), col: Color) {
        let (x0, c) = if self.left { (SIZE.0 - x - 4.0, (!corner.0, corner.1)) } else { (x, corner) };
        self.p.fillet(self.r.x + x0, self.r.y + y, 4.0, c, col);
    }
    /// A small "z" over a sleeping animal.
    fn z(&self, x: f32, y: f32, col: Color) {
        self.p.text("z", rect(self.x(x) - 2.0, self.r.y + y, 6.0, 8.0), Ui::style(7.0, 700, col, Align::Left));
    }
    /// Feet or legs, apart by `spread` when walking.
    fn feet(&self, a: f32, b: f32, pose: Pose, w: f32, col: Color) {
        let s = match pose {
            Pose::StepA => 1.5,
            Pose::StepB => -1.5,
            _ => 0.0,
        };
        self.round(a - s, 20.0, w, 2.6, col);
        self.round(b + s, 20.0, w, 2.6, col);
    }
}

/// Picture `n` of the strip of `kind` into `r`.
pub fn draw(p: &Painter, kind: PetKind, n: usize, r: Rect, dark: bool) {
    let (pose, left) = pose_of(n);
    let pen = Pen { p, r, left };
    let z = if dark { rgb(0xd8d4e8) } else { rgb(0x6a6480) };
    // Walking bobs a little.
    let bob = if pose == Pose::StepB { -0.6 } else { 0.0 };
    let pen = Pen { r: rect(r.x, r.y + bob, r.w, r.h), ..pen };
    match kind {
        PetKind::Hedgehog => hedgehog(&pen, pose, z),
        PetKind::Bird => bird(&pen, pose, z),
        PetKind::Cat => cat(&pen, pose, z),
    }
}

/// A round brown hedgehog with a pale face.
fn hedgehog(p: &Pen, pose: Pose, z: Color) {
    let (spines, body, face) = (rgb(0x6b4a33), rgb(0x8c6446), rgb(0xe8cfa8));
    if pose == Pose::Sleep {
        // Curled up into a ball.
        for k in 0..7 {
            let a = std::f32::consts::PI * (0.9 + k as f32 * 0.2);
            p.dot(14.0 + 7.5 * a.cos(), 15.0 + 7.0 * a.sin(), 2.6, spines);
        }
        p.dot(14.0, 15.5, 7.2, body);
        p.round(15.5, 14.0, 7.0, 6.0, face);
        p.eye(19.0, 16.5, pose);
        p.z(22.0, 3.0, z);
        return;
    }
    p.feet(8.0, 17.0, pose, 3.2, spines);
    for k in 0..5 {
        p.dot(6.5 + k as f32 * 3.3, 10.5 - (k as f32 - 2.0).abs() * 0.3, 3.0, spines);
    }
    p.round(4.0, 9.0, 19.0, 12.5, body);
    p.round(15.0, 12.0, 9.5, 8.5, face);
    p.eye(20.0, 15.0, pose);
    p.dot(24.2, 17.0, 1.2, INK);
    if pose == Pose::Happy {
        p.dot(18.5, 17.8, 1.3, rgb(0xf0a0a0));
    }
}

/// A plump little bird with a short tail and an orange beak.
fn bird(p: &Pen, pose: Pose, z: Color) {
    let (wing, body, belly, beak) = (rgb(0x3f6a8f), rgb(0x5b8db8), rgb(0xe6eef5), rgb(0xf0a040));
    let low = if pose == Pose::Sleep { 2.0 } else { 0.0 };
    if pose != Pose::Sleep {
        p.feet(11.0, 15.0, pose, 1.2, beak);
    }
    p.round(3.0, 13.0 + low, 6.0, 3.0, wing);
    p.dot(13.5, 14.0 + low, 7.0, body);
    p.dot(15.5, 16.0 + low, 4.6, belly);
    if pose == Pose::Happy {
        // The wing up.
        p.round(5.0, 8.0, 9.0, 5.0, wing);
    } else {
        p.round(6.5, 12.5 + low, 9.0, 5.5, wing);
    }
    p.eye(17.0, 11.5 + low, pose);
    p.round(19.8, 12.3 + low, 3.6, 2.2, beak);
    if pose == Pose::Sleep {
        p.z(22.0, 2.0, z);
    }
}

/// A small grey cat with a pale muzzle and a curling tail.
fn cat(p: &Pen, pose: Pose, z: Color) {
    let (fur, dark, light, nose) = (rgb(0x8a8f99), rgb(0x6c717b), rgb(0xe4e2dc), rgb(0xe89aa0));
    let ears = |y: f32| {
        p.ear(16.0, y, (false, true), fur);
        p.ear(20.5, y, (true, true), fur);
    };
    if pose == Pose::Sleep {
        // A loaf, the tail round its front.
        p.round(4.0, 13.0, 18.0, 9.0, fur);
        ears(6.0);
        p.dot(19.0, 14.0, 5.0, fur);
        p.eye(17.5, 14.5, pose);
        p.eye(21.0, 14.5, pose);
        p.round(6.0, 19.0, 14.0, 3.0, dark);
        p.z(23.0, 2.0, z);
        return;
    }
    let tail = if pose == Pose::Happy { (0.55, 0.9) } else { (0.62, 0.95) };
    p.p.arc(p.x(5.0), p.r.y + 10.0, 5.0, 2.2, if p.left { 1.0 - tail.1 } else { tail.0 }, if p.left { 1.0 - tail.0 } else { tail.1 }, dark);
    p.feet(6.0, 15.0, pose, 2.2, dark);
    p.feet(9.0, 18.0, pose, 2.2, fur);
    p.round(4.0, 12.0, 15.0, 9.0, fur);
    ears(3.0);
    p.dot(20.0, 11.0, 5.5, fur);
    p.eye(18.3, 10.8, pose);
    p.eye(22.0, 10.8, pose);
    p.round(19.6, 12.6, 4.0, 2.4, light);
    p.dot(21.6, 12.8, 0.7, nose);
}
