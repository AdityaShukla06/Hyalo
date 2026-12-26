//! The music card without Windows: which apps it follows (I21), colours that stay readable, the soft picture
//! behind the card (A13) and the decorative shape of a song (A14).
use crate::color::Color;
use crate::config::MusicFrom;

/// Whether the card follows an app, by its id as Windows names the player.
pub fn allowed(from: MusicFrom, apps: &[String], app: &str) -> bool {
    let listed = apps.iter().any(|a| same_app(a, app));
    match from {
        MusicFrom::All => true,
        MusicFrom::Only => listed,
        MusicFrom::Except => !listed,
    }
}

/// Player ids differ in case, and packaged apps add `!App` after the package.
pub fn same_app(a: &str, b: &str) -> bool {
    let base = |s: &str| s.trim().split('!').next().unwrap_or("").to_lowercase();
    !a.trim().is_empty() && (a.eq_ignore_ascii_case(b) || base(a) == base(b))
}

/// Which of the players to show: the wanted one if it is allowed, else the first allowed one after it, else
/// none. `wanted` is its place in `players`.
pub fn choose(from: MusicFrom, apps: &[String], players: &[&str], wanted: Option<usize>) -> Option<usize> {
    let n = players.len();
    let start = wanted.filter(|w| *w < n).unwrap_or(0);
    (0..n).map(|i| (start + i) % n).find(|&i| allowed(from, apps, players[i]))
}

/// A short, friendly name for a player id: `Spotify.exe` → Spotify, `Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic` → ZuneMusic.
pub fn app_name(id: &str) -> String {
    let s = id.rsplit(['\\', '/']).next().unwrap_or(id);
    let s = s.split('!').next_back().unwrap_or(s);
    let s = s.strip_suffix(".exe").or_else(|| s.strip_suffix(".EXE")).unwrap_or(s);
    let s = s.split('_').next().unwrap_or(s);
    let s = s.rsplit('.').next().unwrap_or(s);
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// The same hue, lighter or darker until it stands out from `bg` by at least `min` (a WCAG contrast ratio).
pub fn readable_on(c: Color, bg: Color, min: f32) -> Color {
    if c.contrast(bg) >= min {
        return c;
    }
    let (h, s, l0) = c.hsl();
    let lighter = bg.luminance() < 0.4;
    let mut best = c;
    for i in 1..=40 {
        let l = if lighter { l0 + (1.0 - l0) * i as f32 / 40.0 } else { l0 * (1.0 - i as f32 / 40.0) };
        best = Color::from_hsl(h, s, l);
        if best.contrast(bg) >= min {
            return best;
        }
    }
    best
}

/// The soft picture behind the card: the cover made small and blurred, once per song. The compositor scales
/// it up, which blurs it further for free. `rgba` is straight RGBA of `w`×`h`; the result is premultiplied BGRA
/// of `SOFT`×`SOFT`, toned towards dark or light so that text on it stays readable.
pub const SOFT: u32 = 24;
pub fn soft_backdrop(rgba: &[u8], w: u32, h: u32, dark: bool) -> Vec<u8> {
    let n = SOFT as usize;
    let mut px = vec![[0f32; 3]; n * n];
    if w == 0 || h == 0 || rgba.len() < (w * h * 4) as usize {
        return vec![0; n * n * 4];
    }
    // Average each cell of the cover.
    for y in 0..n {
        for x in 0..n {
            let (x0, x1) = (x * w as usize / n, ((x + 1) * w as usize / n).max(x * w as usize / n + 1).min(w as usize));
            let (y0, y1) = (y * h as usize / n, ((y + 1) * h as usize / n).max(y * h as usize / n + 1).min(h as usize));
            let mut sum = [0f32; 3];
            let mut k = 0f32;
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let i = (yy * w as usize + xx) * 4;
                    for c in 0..3 {
                        sum[c] += rgba[i + c] as f32;
                    }
                    k += 1.0;
                }
            }
            px[y * n + x] = sum.map(|s| s / k.max(1.0) / 255.0);
        }
    }
    // Two passes of a box blur, with the edges held.
    for _ in 0..2 {
        for horizontal in [true, false] {
            let src = px.clone();
            for y in 0..n {
                for x in 0..n {
                    let mut sum = [0f32; 3];
                    for d in -3i32..=3 {
                        let (xx, yy) = if horizontal { ((x as i32 + d).clamp(0, n as i32 - 1) as usize, y) } else { (x, (y as i32 + d).clamp(0, n as i32 - 1) as usize) };
                        let p = src[yy * n + xx];
                        for c in 0..3 {
                            sum[c] += p[c];
                        }
                    }
                    px[y * n + x] = sum.map(|s| s / 7.0);
                }
            }
        }
    }
    // Toned: colourful, but quiet enough for text.
    let mut out = Vec::with_capacity(n * n * 4);
    for p in px {
        let c = Color { r: p[0], g: p[1], b: p[2], a: 1.0 };
        let (hh, s, l) = c.hsl();
        let c = if dark {
            readable_on(Color::from_hsl(hh, (s * 1.15).min(0.8), (l * 0.55).clamp(0.10, 0.30)), Color::WHITE, 7.5)
        } else {
            readable_on(Color::from_hsl(hh, (s * 0.9).min(0.6), (0.80 + l * 0.12).clamp(0.80, 0.90)), crate::color::rgb(0x1a1a1a), 7.5)
        };
        out.extend([(c.b * 255.0) as u8, (c.g * 255.0) as u8, (c.r * 255.0) as u8, 255]);
    }
    out
}

/// A stable shape for a song that has no real waveform: `n` heights between 0.2 and 1, made from its name.
/// It is decorative and says nothing about the sound.
pub fn song_shape(name: &str, n: usize) -> Vec<f32> {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in name.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    let mut out = Vec::with_capacity(n);
    let mut prev = 0.5f32;
    for i in 0..n {
        h ^= h << 13;
        h ^= h >> 7;
        h ^= h << 17;
        let r = (h % 1000) as f32 / 1000.0;
        // Louder in the middle of a song, a little quieter at both ends, and never jumping too far.
        let arc = (std::f32::consts::PI * (i as f32 + 0.5) / n.max(1) as f32).sin();
        let v = (0.25 + 0.55 * r) * (0.55 + 0.45 * arc);
        prev = prev * 0.35 + v * 0.65;
        out.push(prev.clamp(0.2, 1.0));
    }
    out
}

/// A shape from what was heard so far: the levels kept per slot of the song, smoothed; slots not heard yet
/// keep the decorative shape.
pub fn heard_shape(heard: &[Option<f32>], fallback: &[f32]) -> Vec<f32> {
    heard.iter().zip(fallback.iter().chain(std::iter::repeat(&0.4))).map(|(h, f)| h.map_or(*f, |v| (0.2 + v * 0.8).clamp(0.2, 1.0))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::rgb;

    #[test]
    fn the_app_filter() {
        let apps = vec!["Spotify.exe".to_string(), "Microsoft.ZuneMusic_8wekyb3d8bbwe!App".to_string()];
        assert!(allowed(MusicFrom::All, &apps, "chrome"));
        assert!(allowed(MusicFrom::Only, &apps, "spotify.exe"));
        assert!(allowed(MusicFrom::Only, &apps, "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), "the same package");
        assert!(!allowed(MusicFrom::Only, &apps, "Chrome"));
        assert!(!allowed(MusicFrom::Except, &apps, "Spotify.exe"));
        assert!(allowed(MusicFrom::Except, &apps, "Chrome"));
        assert!(!allowed(MusicFrom::Only, &[], "Chrome"), "only an empty list allows nothing");
        assert!(!same_app("", ""));
    }
    #[test]
    fn the_next_allowed_player_or_none() {
        let apps = vec!["Spotify.exe".to_string()];
        let players = ["Chrome", "Firefox", "Spotify.exe"];
        assert_eq!(choose(MusicFrom::Only, &apps, &players, Some(0)), Some(2), "the browser plays, but only the music player counts");
        assert_eq!(choose(MusicFrom::Except, &apps, &players, Some(2)), Some(0), "the next one after it, around");
        assert_eq!(choose(MusicFrom::All, &apps, &players, Some(1)), Some(1));
        assert_eq!(choose(MusicFrom::Only, &apps, &["Chrome"], Some(0)), None, "nothing at all");
        assert_eq!(choose(MusicFrom::All, &apps, &[], None), None);
        assert_eq!(choose(MusicFrom::All, &apps, &players, Some(9)), Some(0));
    }
    #[test]
    fn names_of_players() {
        assert_eq!(app_name("Spotify.exe"), "Spotify");
        assert_eq!(app_name("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), "ZuneMusic");
        assert_eq!(app_name(r"C:\Program Files\foobar2000\foobar2000.exe"), "Foobar2000");
        assert_eq!(app_name("chrome"), "Chrome");
        assert_eq!(app_name(""), "");
    }
    #[test]
    fn colours_are_clamped_for_contrast() {
        let dark_card = rgb(0x1c1c22);
        let light_card = rgb(0xf3f3f5);
        for c in [rgb(0x101040), rgb(0x3a0000), rgb(0xffff80), rgb(0xf0f0f0), rgb(0x808080), rgb(0x00ff00)] {
            for (bg, min) in [(dark_card, 4.5), (light_card, 4.5), (dark_card, 3.0)] {
                let out = readable_on(c, bg, min);
                assert!(out.contrast(bg) >= min - 0.01, "{} on {} gives {}", c.hex(), bg.hex(), out.contrast(bg));
            }
        }
        // A colour that already reads well is left alone.
        assert_eq!(readable_on(rgb(0xffd060), dark_card, 4.5), rgb(0xffd060));
    }
    #[test]
    fn the_soft_picture_is_small_and_quiet() {
        let (w, h) = (40u32, 30u32);
        let mut rgba = vec![];
        for y in 0..h {
            for x in 0..w {
                rgba.extend([(x * 6) as u8, (y * 8) as u8, 200, 255]);
            }
        }
        let dark = soft_backdrop(&rgba, w, h, true);
        assert_eq!(dark.len(), (SOFT * SOFT * 4) as usize);
        let white_text = Color::WHITE;
        for p in dark.chunks(4) {
            let c = Color { r: p[2] as f32 / 255.0, g: p[1] as f32 / 255.0, b: p[0] as f32 / 255.0, a: 1.0 };
            assert!(white_text.contrast(c) >= 7.0, "white text stays readable on {}", c.hex());
        }
        let light = soft_backdrop(&rgba, w, h, false);
        for p in light.chunks(4) {
            let c = Color { r: p[2] as f32 / 255.0, g: p[1] as f32 / 255.0, b: p[0] as f32 / 255.0, a: 1.0 };
            assert!(rgb(0x1a1a1a).contrast(c) >= 7.0);
        }
        assert!(soft_backdrop(&[], 0, 0, true).iter().all(|b| *b == 0), "no picture, nothing");
        assert!(soft_backdrop(&[1, 2, 3], 9, 9, true).iter().all(|b| *b == 0), "too few bytes");
    }
    #[test]
    fn a_song_shape_is_stable_and_bounded() {
        let a = song_shape("Paper Moon\u{1f}Glass Owls", 48);
        assert_eq!(a, song_shape("Paper Moon\u{1f}Glass Owls", 48), "the same song, the same shape");
        assert_ne!(a, song_shape("Iron Moon\u{1f}Glass Owls", 48));
        assert_eq!(a.len(), 48);
        assert!(a.iter().all(|v| (0.2..=1.0).contains(v)));
        assert!(song_shape("", 0).is_empty());
        let heard = heard_shape(&[Some(1.0), None, Some(0.0)], &a);
        assert_eq!(heard[0], 1.0);
        assert_eq!(heard[1], a[1]);
        assert_eq!(heard[2], 0.2);
    }
}
