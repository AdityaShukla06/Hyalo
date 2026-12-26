//! Live wallpaper arithmetic without Windows: how a video fits a screen and how its colours are changed.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    /// Cover the whole screen, cutting off what sticks out.
    #[default]
    Fill,
    /// Show all of the video, with bars where it does not reach.
    Fit,
    /// Cover the screen and change the proportions.
    Stretch,
}

/// The part of the video to show (left, top, right, bottom, from 0 to 1) and where on the screen
/// (x, y, width, height in pixels).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub src: [f32; 4],
    pub dst: [i32; 4],
}

pub fn place(fit: Fit, video: (u32, u32), screen: (u32, u32)) -> Placement {
    let full = Placement { src: [0.0, 0.0, 1.0, 1.0], dst: [0, 0, screen.0 as i32, screen.1 as i32] };
    if video.0 == 0 || video.1 == 0 || screen.0 == 0 || screen.1 == 0 {
        return full;
    }
    let (vw, vh, sw, sh) = (video.0 as f64, video.1 as f64, screen.0 as f64, screen.1 as f64);
    let (va, sa) = (vw / vh, sw / sh);
    match fit {
        Fit::Stretch => full,
        Fit::Fill => {
            if va > sa {
                // Wider than the screen: cut the sides.
                let keep = sa / va;
                let cut = ((1.0 - keep) / 2.0) as f32;
                Placement { src: [cut, 0.0, 1.0 - cut, 1.0], ..full }
            } else {
                let keep = va / sa;
                let cut = ((1.0 - keep) / 2.0) as f32;
                Placement { src: [0.0, cut, 1.0, 1.0 - cut], ..full }
            }
        }
        Fit::Fit => {
            if va > sa {
                let h = (sw / va).round() as i32;
                Placement { dst: [0, (screen.1 as i32 - h) / 2, screen.0 as i32, h], ..full }
            } else {
                let w = (sh * va).round() as i32;
                Placement { dst: [(screen.0 as i32 - w) / 2, 0, w, screen.1 as i32], ..full }
            }
        }
    }
}

/// Whether the video has more pixels than the screen it is on: it then costs more and looks the same.
pub fn larger_than(video: (u32, u32), screen: (u32, u32)) -> bool {
    // A little margin, so that 1920×1088 on a 1080 screen does not count.
    video.0 as u64 * video.1 as u64 > screen.0 as u64 * screen.1 as u64 * 11 / 10
}

/// How the colours of the video are changed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Colours {
    /// Degrees, -180 to 180.
    pub hue: f32,
    /// 0 is grey, 1 as made, up to 2.
    pub saturation: f32,
    /// -1 to 1, 0 as made.
    pub brightness: f32,
    /// 0 is flat grey, 1 as made, up to 2.
    pub contrast: f32,
}

impl Default for Colours {
    fn default() -> Self {
        Colours { hue: 0.0, saturation: 1.0, brightness: 0.0, contrast: 1.0 }
    }
}

impl Colours {
    /// As the video was made: then the colour step is skipped completely.
    pub fn as_made(&self) -> bool {
        self.hue.abs() < 0.5 && (self.saturation - 1.0).abs() < 0.005 && self.brightness.abs() < 0.005 && (self.contrast - 1.0).abs() < 0.005
    }

    pub fn clamped(self) -> Self {
        let f = |v: f32, lo: f32, hi: f32, d: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
        Colours { hue: f(self.hue, -180.0, 180.0, 0.0), saturation: f(self.saturation, 0.0, 2.0, 1.0), brightness: f(self.brightness, -1.0, 1.0, 0.0), contrast: f(self.contrast, 0.0, 2.0, 1.0) }
    }

    /// One 5×4 colour matrix that does all four at once, in the layout of Direct2D's colour matrix effect:
    /// rows are what red, green, blue, alpha and 1 add to the output red, green, blue and alpha.
    pub fn matrix(&self) -> [f32; 20] {
        let c = self.clamped();
        // Hue rotation and saturation as in the SVG filter specification (luminance weights 0.213, 0.715, 0.072).
        let (s, co) = (c.hue.to_radians().sin(), c.hue.to_radians().cos());
        let hue = [
            [0.213 + co * 0.787 - s * 0.213, 0.715 - co * 0.715 - s * 0.715, 0.072 - co * 0.072 + s * 0.928],
            [0.213 - co * 0.213 + s * 0.143, 0.715 + co * 0.285 + s * 0.140, 0.072 - co * 0.072 - s * 0.283],
            [0.213 - co * 0.213 - s * 0.787, 0.715 - co * 0.715 + s * 0.715, 0.072 + co * 0.928 + s * 0.072],
        ];
        let v = c.saturation;
        let sat = [[0.213 + 0.787 * v, 0.715 - 0.715 * v, 0.072 - 0.072 * v], [0.213 - 0.213 * v, 0.715 + 0.285 * v, 0.072 - 0.072 * v], [0.213 - 0.213 * v, 0.715 - 0.715 * v, 0.072 + 0.928 * v]];
        // m[out][in] = sat · hue, then contrast around the middle grey, then brightness.
        let mut m = [[0f32; 3]; 3];
        for (o, row) in m.iter_mut().enumerate() {
            for (i, cell) in row.iter_mut().enumerate() {
                *cell = (0..3).map(|k| sat[o][k] * hue[k][i]).sum::<f32>() * c.contrast;
            }
        }
        let offset = 0.5 * (1.0 - c.contrast) + c.brightness;
        let mut d = [0f32; 20];
        for i in 0..3 {
            for o in 0..3 {
                d[i * 4 + o] = m[o][i];
            }
        }
        d[15] = 1.0; // alpha stays
        d[16..19].copy_from_slice(&[offset; 3]);
        d
    }

    /// What the matrix does to one colour (0 to 1 each), for the still picture and for tests.
    pub fn apply(&self, rgb: [f32; 3]) -> [f32; 3] {
        let d = self.matrix();
        let mut out = [0f32; 3];
        for (o, v) in out.iter_mut().enumerate() {
            *v = (rgb[0] * d[o] + rgb[1] * d[4 + o] + rgb[2] * d[8 + o] + d[16 + o]).clamp(0.0, 1.0);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01)
    }

    #[test]
    fn fill_cuts_and_fit_letterboxes() {
        // A 4:3 video on a 16:9 screen.
        let p = place(Fit::Fill, (1440, 1080), (1920, 1080));
        assert_eq!(p.dst, [0, 0, 1920, 1080]);
        assert!((p.src[1] - 0.125).abs() < 1e-3 && (p.src[3] - 0.875).abs() < 1e-3 && p.src[0] == 0.0);
        let p = place(Fit::Fit, (1440, 1080), (1920, 1080));
        assert_eq!(p.dst, [240, 0, 1440, 1080]);
        assert_eq!(p.src, [0.0, 0.0, 1.0, 1.0]);
        // A wide video on a 16:10 screen.
        let p = place(Fit::Fit, (2560, 1080), (1920, 1200));
        assert_eq!(p.dst[2], 1920);
        assert_eq!(p.dst[1] * 2 + p.dst[3], 1200);
        let p = place(Fit::Fill, (2560, 1080), (1920, 1200));
        assert!(p.src[0] > 0.0 && p.src[1] == 0.0);
        assert_eq!(place(Fit::Stretch, (640, 480), (1920, 1080)).dst, [0, 0, 1920, 1080]);
        // Same shape: everything is shown either way.
        assert_eq!(place(Fit::Fill, (3840, 2160), (1920, 1080)).src, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(place(Fit::Fit, (0, 0), (1920, 1080)).dst, [0, 0, 1920, 1080]);
    }

    #[test]
    fn larger_videos_are_noticed() {
        assert!(larger_than((3840, 2160), (1920, 1080)));
        assert!(!larger_than((1920, 1088), (1920, 1080)));
        assert!(!larger_than((1280, 720), (1920, 1080)));
    }

    #[test]
    fn as_made_changes_nothing() {
        let c = Colours::default();
        assert!(c.as_made());
        for rgb in [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [0.2, 0.5, 0.9], [1.0, 0.0, 0.0]] {
            assert!(near(c.apply(rgb), rgb), "{rgb:?}");
        }
    }

    #[test]
    fn each_slider_does_what_it_says() {
        let grey = Colours { saturation: 0.0, ..Default::default() }.apply([1.0, 0.0, 0.0]);
        assert!((grey[0] - grey[1]).abs() < 0.01 && (grey[1] - grey[2]).abs() < 0.01);
        let flat = Colours { contrast: 0.0, ..Default::default() }.apply([0.9, 0.1, 0.3]);
        assert!(near(flat, [0.5, 0.5, 0.5]));
        let bright = Colours { brightness: 0.2, ..Default::default() }.apply([0.3, 0.3, 0.3]);
        assert!(near(bright, [0.5, 0.5, 0.5]));
        // A third of a turn makes red mostly green; half a turn and back is where it started.
        let turned = Colours { hue: 120.0, ..Default::default() }.apply([1.0, 0.0, 0.0]);
        assert!(turned[1] > turned[0] && turned[1] > turned[2], "{turned:?}");
        // Grey has no hue to turn.
        assert!(near(Colours { hue: 77.0, ..Default::default() }.apply([0.4, 0.4, 0.4]), [0.4, 0.4, 0.4]));
        assert!(!Colours { hue: 10.0, ..Default::default() }.as_made());
    }

    #[test]
    fn nonsense_is_clamped() {
        let c = Colours { hue: 900.0, saturation: f32::NAN, brightness: -5.0, contrast: 9.0 }.clamped();
        assert_eq!(c, Colours { hue: 180.0, saturation: 1.0, brightness: -1.0, contrast: 2.0 });
    }
}
