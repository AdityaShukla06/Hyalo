//! Surfaces: what the glass of the island, the bar and the panels is made of.
//!
//! A surface is data: a backdrop, colours for light and dark, a rim, maybe its own accent. A new one is a
//! few lines in [`ALL`]. Which backdrop is really used also depends on the moment (battery saver, a
//! video behind, a maximised window), and that is decided by [`base`] and [`solid_bar`].
use crate::color::{rgb, Color};

/// The parts that can each have their own surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Island,
    Bar,
    Panels,
}

/// What lies behind the tint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backdrop {
    /// An opaque colour.
    Plain,
    /// What is behind, not blurred, under a tint.
    Clear,
    /// What is behind, blurred live by Windows.
    Live,
    /// A blurred picture of the wallpaper, painted once.
    Picture,
    /// What is behind, bent at the edges by a helper process.
    Liquid,
    /// A painted metal gradient that answers to the pointer.
    Metal,
}

/// Something that moves on its own, now and then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moves {
    Still,
    /// The light on the metal follows the pointer.
    Sheen,
    /// A little snow falls on the island.
    Snow,
}

/// The colours of one side, dark or light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    pub dark: bool,
    /// The tint, top and bottom, without alpha: the alpha comes from [`Surface::alpha`].
    pub top: Color,
    pub bottom: Color,
    pub rim: Color,
    pub text: Color,
    /// Secondary text, as a fraction of `text` over the surface.
    pub dim: f32,
}

const fn tone(dark: bool, top: u32, bottom: u32, rim: Color, text: u32, dim: f32) -> Tone {
    Tone { dark, top: rgb(top), bottom: rgb(bottom), rim, text: rgb(text), dim }
}
const fn white(a: f32) -> Color {
    Color::WHITE.alpha(a)
}
const fn black(a: f32) -> Color {
    Color::BLACK.alpha(a)
}

/// The usual dark and light glass. `None` in the base means: take the hue of the accent.
const DARK: Tone = tone(true, 0x131418, 0x0e0f12, white(0.16), 0xf6f6f8, 0.78);
const LIGHT: Tone = tone(false, 0xf6f6fa, 0xeeeef4, white(0.70), 0x16161a, 0.74);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tones {
    /// Follows the theme.
    Both,
    /// Always dark.
    Dark,
    /// Always light.
    Light,
}

#[derive(Clone, Copy, Debug)]
pub struct Surface {
    pub id: &'static str,
    pub title: &'static str,
    pub group: &'static str,
    pub backdrop: Backdrop,
    pub tones: Tones,
    pub dark: Tone,
    pub light: Tone,
    /// The least tint alpha, at the lowest tint setting. Chosen so that text stays readable over white and
    /// black (the test below checks it). Ignored for opaque backdrops.
    pub floor: f32,
    /// Its own accent, or `None` for the user's.
    pub accent: Option<Color>,
    /// The tint takes the hue of the accent.
    pub tinted_by_accent: bool,
    pub moves: Moves,
}

/// One row of the table: a value per column, so the table reads as one.
#[allow(clippy::too_many_arguments)]
const fn s(id: &'static str, title: &'static str, group: &'static str, backdrop: Backdrop, tones: Tones, dark: Tone, light: Tone, floor: f32) -> Surface {
    Surface { id, title, group, backdrop, tones, dark, light, floor, accent: None, tinted_by_accent: false, moves: Moves::Still }
}
impl Surface {
    const fn accent(mut self, c: u32) -> Self {
        self.accent = Some(rgb(c));
        self
    }
    const fn by_accent(mut self) -> Self {
        self.tinted_by_accent = true;
        self
    }
    const fn moving(mut self, m: Moves) -> Self {
        self.moves = m;
        self
    }
    /// Whether what is behind shows through.
    pub fn see_through(&self) -> bool {
        matches!(self.backdrop, Backdrop::Clear | Backdrop::Live | Backdrop::Picture | Backdrop::Liquid)
    }
    /// The tone for the theme Windows or the user chose.
    pub fn tone(&self, dark: bool) -> Tone {
        match self.tones {
            Tones::Dark => self.dark,
            Tones::Light => self.light,
            Tones::Both if dark => self.dark,
            Tones::Both => self.light,
        }
    }
    /// The tint's alpha for a tint setting from 0 (least) to 1 (most).
    pub fn alpha(&self, tint: f32) -> f32 {
        if !self.see_through() {
            return 1.0;
        }
        let t = if tint.is_finite() { tint.clamp(0.0, 1.0) } else { 0.5 };
        self.floor + (0.97 - self.floor) * t
    }
}

/// Every surface, in the order they are offered.
pub static ALL: &[Surface] = &[
    s("frosted", "Frosted", "Blurred", Backdrop::Live, Tones::Both, DARK, LIGHT, 0.72).by_accent(),
    s("wallpaper", "Wallpaper glass", "Cheap glass", Backdrop::Picture, Tones::Both, DARK, LIGHT, 0.72).by_accent(),
    s("clear", "Clear", "See-through", Backdrop::Clear, Tones::Both, tone(true, 0x101114, 0x0c0d10, white(0.22), 0xffffff, 0.78), tone(false, 0xfafafc, 0xf2f2f6, white(0.8), 0x111114, 0.74), 0.68),
    s(
        "liquid",
        "Liquid glass",
        "Bending",
        Backdrop::Liquid,
        Tones::Both,
        tone(true, 0x16171c, 0x101116, white(0.34), 0xffffff, 0.78),
        tone(false, 0xf8f8fc, 0xf0f0f6, white(0.9), 0x111114, 0.74),
        0.7,
    ),
    s("black", "Black", "Plain", Backdrop::Plain, Tones::Dark, tone(true, 0x111114, 0x0d0d10, white(0.1), 0xf4f4f6, 0.66), LIGHT, 1.0),
    s("pure-black", "Pure black", "Plain", Backdrop::Plain, Tones::Dark, tone(true, 0x000000, 0x000000, white(0.08), 0xffffff, 0.66), LIGHT, 1.0),
    s("graphite", "Graphite", "Plain", Backdrop::Plain, Tones::Dark, tone(true, 0x2a2b30, 0x232428, white(0.12), 0xf4f4f6, 0.70), LIGHT, 1.0),
    s("white", "White", "Plain", Backdrop::Plain, Tones::Light, DARK, tone(false, 0xfdfdfe, 0xf6f6f8, black(0.08), 0x141416, 0.64), 1.0),
    s("steel", "Steel", "Metal", Backdrop::Metal, Tones::Dark, tone(true, 0x3a3d44, 0x1c1e22, white(0.28), 0xf6f7f9, 0.74), LIGHT, 1.0).moving(Moves::Sheen),
    s("silver", "Silver", "Metal", Backdrop::Metal, Tones::Light, DARK, tone(false, 0xe6e8ec, 0xbfc3ca, white(0.85), 0x121316, 0.70), 1.0).moving(Moves::Sheen),
    s("apricot", "Apricot", "Soft", Backdrop::Picture, Tones::Light, DARK, tone(false, 0xffe6d5, 0xffd9c4, rgb(0xffffff).alpha(0.8), 0x2b1a12, 0.76), 0.86).accent(0xc2541c),
    s("mint", "Mint", "Soft", Backdrop::Picture, Tones::Light, DARK, tone(false, 0xdcf5e8, 0xc9eedb, rgb(0xffffff).alpha(0.8), 0x10261b, 0.76), 0.86).accent(0x1d7a50),
    s("lavender", "Lavender", "Soft", Backdrop::Picture, Tones::Light, DARK, tone(false, 0xeae3fb, 0xddd3f7, rgb(0xffffff).alpha(0.8), 0x1d1430, 0.76), 0.86).accent(0x6b46c1),
    s("sky", "Sky", "Soft", Backdrop::Picture, Tones::Light, DARK, tone(false, 0xdcebfb, 0xcadff7, rgb(0xffffff).alpha(0.8), 0x0f1d2e, 0.76), 0.86).accent(0x1f63b8),
    s("aurora", "Aurora", "Tinted", Backdrop::Live, Tones::Dark, tone(true, 0x2a1552, 0x0a3644, rgb(0xb9a8ff).alpha(0.4), 0xffffff, 0.80), LIGHT, 0.78).accent(0x5ee6c8),
    s("snowfall", "Snowfall", "Seasonal", Backdrop::Picture, Tones::Dark, tone(true, 0x1a2a44, 0x10192b, rgb(0xdbe9ff).alpha(0.4), 0xffffff, 0.80), LIGHT, 0.76).accent(0x8cc8ff).moving(Moves::Snow),
];

pub fn find(id: &str) -> Option<&'static Surface> {
    ALL.iter().find(|s| s.id == id)
}
/// A surface by id, the default for an unknown one.
pub fn get(id: &str) -> &'static Surface {
    find(id).unwrap_or(&ALL[0])
}

/// What is going on that changes how the glass can be made.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Now {
    /// Windows' "Transparency effects" are on.
    pub transparency: bool,
    pub saver: bool,
    /// A live wallpaper plays behind the bar on this screen.
    pub video: bool,
    /// "Save power over live wallpaper".
    pub still_over_video: bool,
    /// The liquid glass helper runs and has delivered a picture.
    pub liquid_ready: bool,
    /// Liquid glass should show in recordings, or a recording program is running.
    pub recorded: bool,
}

/// The backdrop that is really used now.
pub fn base(s: &Surface, n: &Now) -> Backdrop {
    let b = s.backdrop;
    if s.see_through() && (!n.transparency || n.saver) {
        return Backdrop::Plain;
    }
    match b {
        // Liquid glass needs the island left out of captures; when it must show there, or the helper is not
        // ready, frosted glass takes its place.
        Backdrop::Liquid if !n.liquid_ready || n.recorded => live(n),
        Backdrop::Live => live(n),
        Backdrop::Metal if n.saver => Backdrop::Plain,
        _ => b,
    }
}
fn live(n: &Now) -> Backdrop {
    // Blurring a playing video costs the graphics card every frame; its still picture looks the same.
    if n.video && n.still_over_video {
        Backdrop::Picture
    } else {
        Backdrop::Live
    }
}

/// The colour an opaque surface shows: the tint's top colour for this theme.
pub fn plain(s: &Surface, dark: bool) -> Color {
    let t = s.tone(dark);
    t.top.mix(t.bottom, 0.5)
}

/// Whether moving surfaces may move: only while the pointer is near or for a few seconds after a change,
/// never on battery saver.
pub fn may_move(s: &Surface, saver: bool, pointer_near: bool, since_change_ms: u64) -> bool {
    s.moves != Moves::Still && !saver && (pointer_near || since_change_ms < SETTLE_MS)
}
/// How long a moving surface keeps moving after a change.
pub const SETTLE_MS: u64 = 4000;

/// The bar on one screen turns nearly solid while a window is maximised there or reaches it.
/// `since_ms`: how long that has been so (or not so). Waits a little first, so quick switching does not flicker.
pub fn solid_bar(on: bool, reached: bool, since_ms: u64) -> Option<bool> {
    if !on {
        return Some(false);
    }
    (since_ms >= SOLID_WAIT_MS).then_some(reached)
}
pub const SOLID_WAIT_MS: u64 = 120;
/// How long the bar fades to solid and back.
pub const SOLID_FADE_MS: u64 = 200;

/// The colour of `top` drawn over `under` at its alpha.
pub fn over(top: Color, under: Color) -> Color {
    let a = top.a;
    Color { r: top.r * a + under.r * (1.0 - a), g: top.g * a + under.g * (1.0 - a), b: top.b * a + under.b * (1.0 - a), a: 1.0 }
}

/// The weakest contrast of normal and secondary text on this surface, over a white, a black and a busy (mid
/// grey, saturated red, saturated blue) background, at the lowest tint. Metal is checked at both ends of its gradient.
pub fn worst_contrast(s: &Surface, dark: bool) -> f32 {
    let t = s.tone(dark);
    let a = s.alpha(0.0);
    let behind: &[Color] = if s.see_through() { &[Color::WHITE, Color::BLACK, rgb(0x808080), rgb(0xff2020), rgb(0x2040ff), rgb(0x20ff40)] } else { &[Color::BLACK] };
    let mut worst = f32::MAX;
    for b in behind {
        for tint in [t.top, t.bottom] {
            let bg = over(tint.alpha(a), *b);
            for ink in [t.text, t.text.alpha(t.dim)] {
                worst = worst.min(over(ink, bg).contrast(bg));
            }
        }
    }
    worst
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_readable_on_every_surface_over_the_worst_background() {
        for s in ALL {
            for dark in [true, false] {
                let c = worst_contrast(s, dark);
                assert!(c >= 4.5, "{} {}: {c:.2}", s.id, if dark { "dark" } else { "light" });
            }
        }
    }

    #[test]
    fn its_own_accent_is_readable_too() {
        for s in ALL {
            let Some(a) = s.accent else { continue };
            let t = s.tone(true);
            let t = if s.tones == Tones::Light { s.light } else { t };
            let bg = over(t.top.alpha(s.alpha(1.0)), if t.dark { Color::BLACK } else { Color::WHITE });
            assert!(a.contrast(bg) >= 3.0, "{}: {:.2}", s.id, a.contrast(bg));
        }
    }

    #[test]
    fn ids_are_unique_and_the_table_is_complete() {
        let mut seen = std::collections::HashSet::new();
        for s in ALL {
            assert!(seen.insert(s.id), "{} twice", s.id);
        }
        for g in ["Plain", "See-through", "Blurred", "Cheap glass", "Bending", "Metal", "Soft", "Tinted", "Seasonal"] {
            assert!(ALL.iter().any(|s| s.group == g), "{g}");
        }
        assert_eq!(ALL.iter().filter(|s| s.group == "Soft").count(), 4);
        assert_eq!(plain(get("pure-black"), true), Color::BLACK, "true black for OLED");
        assert_eq!(get("nonsense").id, "frosted");
    }

    #[test]
    fn the_moment_decides_the_backdrop() {
        let normal = Now { transparency: true, still_over_video: true, ..Now::default() };
        let frosted = get("frosted");
        assert_eq!(base(frosted, &normal), Backdrop::Live);
        assert_eq!(base(frosted, &Now { transparency: false, ..normal }), Backdrop::Plain, "no transparency in Windows");
        assert_eq!(base(frosted, &Now { saver: true, ..normal }), Backdrop::Plain, "battery saver");
        assert_eq!(base(get("clear"), &Now { saver: true, ..normal }), Backdrop::Plain);
        assert_eq!(base(frosted, &Now { video: true, ..normal }), Backdrop::Picture, "a video behind");
        assert_eq!(base(frosted, &Now { video: true, still_over_video: false, ..normal }), Backdrop::Live);
        assert_eq!(base(get("black"), &Now { transparency: false, ..normal }), Backdrop::Plain);
        assert_eq!(base(get("wallpaper"), &Now { video: true, ..normal }), Backdrop::Picture);
        // Liquid glass falls back to frosted until its helper is ready, and when it must show in recordings.
        let liquid = get("liquid");
        assert_eq!(base(liquid, &normal), Backdrop::Live);
        assert_eq!(base(liquid, &Now { liquid_ready: true, ..normal }), Backdrop::Liquid);
        assert_eq!(base(liquid, &Now { liquid_ready: true, recorded: true, ..normal }), Backdrop::Live);
        assert_eq!(base(liquid, &Now { liquid_ready: true, video: true, recorded: true, ..normal }), Backdrop::Picture);
        assert_eq!(base(get("steel"), &normal), Backdrop::Metal);
        assert_eq!(base(get("steel"), &Now { saver: true, ..normal }), Backdrop::Plain, "metal stands still on battery saver");
    }

    #[test]
    fn moving_surfaces_rest_when_idle() {
        let steel = get("steel");
        assert!(may_move(steel, false, true, 99_999));
        assert!(may_move(steel, false, false, 100));
        assert!(!may_move(steel, false, false, SETTLE_MS), "idle draws nothing");
        assert!(!may_move(steel, true, true, 0), "never on battery saver");
        assert!(!may_move(get("frosted"), false, true, 0));
        assert!(may_move(get("snowfall"), false, true, 0));
    }

    #[test]
    fn the_bar_waits_before_turning_solid() {
        assert_eq!(solid_bar(true, true, 50), None, "too soon");
        assert_eq!(solid_bar(true, true, 120), Some(true));
        assert_eq!(solid_bar(true, false, 120), Some(false));
        assert_eq!(solid_bar(false, true, 999), Some(false), "switched off");
    }

    #[test]
    fn old_files_keep_their_glass_and_size() {
        use crate::config::Config;
        assert_eq!(Config::parse("[look]\nglass = \"wallpaper\"\n").look.surface, "wallpaper");
        assert_eq!(Config::parse("[look]\nglass = \"solid\"\ntheme = \"light\"\n").look.surface, "white");
        assert_eq!(Config::parse("[look]\nglass = \"solid\"\nsurface = \"steel\"\n").look.surface, "steel");
        assert_eq!(Config::parse("[general]\nsize = \"large\"\n").general.scale, 1.14);
        assert_eq!(Config::parse("[look]\nsurface = \"nope\"\nsurface_bar = \"nope\"\n").look.surface_of(Part::Bar).id, "frosted");
        let c = Config::parse("[look]\nsurface = \"mint\"\nsurface_panels = \"black\"\n");
        assert_eq!((c.look.surface_of(Part::Bar).id, c.look.surface_of(Part::Panels).id), ("mint", "black"));
    }

    #[test]
    fn tint_runs_from_the_floor_to_nearly_solid() {
        let f = get("frosted");
        assert_eq!(f.alpha(0.0), f.floor);
        assert!((f.alpha(1.0) - 0.97).abs() < 1e-6);
        assert_eq!(get("black").alpha(0.0), 1.0);
        assert_eq!(f.alpha(f32::NAN), f.alpha(0.5));
    }
}
