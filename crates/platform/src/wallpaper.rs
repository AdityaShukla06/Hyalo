//! The desktop picture: which it is, what it looks like, and changing it.
use crate::image::{self, Pixels};
use crate::util::take;
use windows::core::*;
use windows::Win32::Foundation::RECT;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;

fn desktop() -> Result<IDesktopWallpaper> {
    unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
}

/// The picture shown at a point of the desktop, or a plain colour if there is none.
pub enum Picture {
    File(String),
    Colour(u8, u8, u8),
}
pub fn current(x: i32, y: i32) -> Picture {
    let read = || -> Result<Picture> {
        unsafe {
            let d = desktop()?;
            let mut path = String::new();
            for i in 0..d.GetMonitorDevicePathCount()? {
                let m = d.GetMonitorDevicePathAt(i)?;
                let r: RECT = d.GetMonitorRECT(PCWSTR(m.0)).unwrap_or_default();
                let here = x >= r.left && x < r.right && y >= r.top && y < r.bottom;
                let p = if here { d.GetWallpaper(PCWSTR(m.0)).map(take).unwrap_or_default() } else { String::new() };
                CoTaskMemFree(Some(m.0 as _));
                if here {
                    path = p;
                    break;
                }
            }
            if path.is_empty() {
                path = d.GetWallpaper(PCWSTR::null()).map(take).unwrap_or_default();
            }
            if !path.is_empty() && std::path::Path::new(&path).is_file() {
                return Ok(Picture::File(path));
            }
            // Live wallpapers leave a copy of a frame here, and so does Windows itself.
            if let Some(a) = std::env::var_os("APPDATA") {
                let p = std::path::Path::new(&a).join(r"Microsoft\Windows\Themes\TranscodedWallpaper");
                if !path.is_empty() && p.is_file() {
                    return Ok(Picture::File(p.to_string_lossy().into_owned()));
                }
            }
            let c = d.GetBackgroundColor()?.0;
            Ok(Picture::Colour(c as u8, (c >> 8) as u8, (c >> 16) as u8))
        }
    };
    read().unwrap_or(Picture::Colour(20, 22, 30))
}

/// The desktop at `w`×`h`, cropped the way Windows fills the screen.
pub fn pixels(p: &Picture, w: u32, h: u32) -> Pixels {
    let plain = |r: u8, g: u8, b: u8| Pixels { w, h, bgra: [b, g, r, 255].repeat((w * h) as usize) };
    match p {
        Picture::Colour(r, g, b) => plain(*r, *g, *b),
        Picture::File(f) => match image::load(f, w.max(h) * 2) {
            Ok(i) => crop(&i, w, h),
            Err(_) => plain(20, 22, 30),
        },
    }
}
fn crop(i: &Pixels, w: u32, h: u32) -> Pixels {
    let k = (w as f32 / i.w as f32).max(h as f32 / i.h as f32);
    let (sw, sh) = ((w as f32 / k) as u32, (h as f32 / k) as u32);
    let (x, y) = ((i.w - sw.min(i.w)) / 2, (i.h - sh.min(i.h)) / 2);
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for r in 0..h {
        let sy = (y + (r as f32 / k) as u32).min(i.h - 1);
        for c in 0..w {
            let sx = (x + (c as f32 / k) as u32).min(i.w - 1);
            let at = ((sy * i.w + sx) * 4) as usize;
            out.extend_from_slice(&i.bgra[at..at + 4]);
        }
    }
    Pixels { w, h, bgra: out }
}

pub fn set(path: &str) -> bool {
    unsafe { desktop().and_then(|d| d.SetWallpaper(PCWSTR::null(), &HSTRING::from(path))).is_ok() }
}

/// Pictures to choose from: next to the current one, in Pictures\Wallpapers, and the ones that come with Windows.
pub fn choices(max: usize) -> Vec<String> {
    let mut dirs = vec![];
    if let Picture::File(f) = current(0, 0) {
        dirs.extend(std::path::Path::new(&f).parent().filter(|p| !p.ends_with("Themes")).map(|p| p.to_path_buf()));
    }
    if let Some(h) = std::env::var_os("USERPROFILE") {
        dirs.push(std::path::Path::new(&h).join(r"Pictures\Wallpapers"));
    }
    if let Some(w) = std::env::var_os("WINDIR") {
        let web = std::path::Path::new(&w).join(r"Web\Wallpaper");
        dirs.extend(std::fs::read_dir(web).into_iter().flatten().flatten().map(|d| d.path()));
    }
    let mut out: Vec<String> = vec![];
    for d in dirs {
        let mut v: Vec<_> = std::fs::read_dir(d)
            .into_iter()
            .flatten()
            .flatten()
            .map(|f| f.path())
            .filter(|p| p.extension().is_some_and(|e| ["jpg", "jpeg", "png", "bmp", "webp", "jxl"].contains(&e.to_string_lossy().to_lowercase().as_str())))
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        v.sort();
        for p in v {
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out.truncate(max);
    out
}

/// The user's own wallpaper on every screen, to be brought back later.
pub fn before() -> Option<smooth_core::live::Before> {
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;
    // SAFETY: COM calls on this thread; strings Windows hands over are freed by `take` and `CoTaskMemFree`.
    unsafe {
        let d = desktop().ok()?;
        let mut b = smooth_core::live::Before::default();
        for i in 0..d.GetMonitorDevicePathCount().ok()? {
            let m = d.GetMonitorDevicePathAt(i).ok()?;
            let id = take(m);
            let path = d.GetWallpaper(&HSTRING::from(id.as_str())).map(take).unwrap_or_default();
            b.pictures.insert(id, path);
        }
        b.position = d.GetPosition().map(|p| p.0).unwrap_or(4);
        b.colour = d.GetBackgroundColor().map(|c| c.0).unwrap_or(0);
        b.kind = crate::util::reg_u32(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers", "BackgroundType").unwrap_or(0);
        if d.GetStatus().is_ok_and(|s| s.0 & DSS_SLIDESHOW.0 != 0) {
            b.kind = 2;
            if let Ok(items) = d.GetSlideshow() {
                for i in 0..items.GetCount().unwrap_or(0) {
                    if let Ok(p) = items.GetItemAt(i).and_then(|it| it.GetDisplayName(SIGDN_FILESYSPATH)) {
                        b.slideshow.push(take(p));
                    }
                }
            }
        }
        Some(b)
    }
}

/// Put a picture on the screen at `rect` (x, y, width, height) only, filling it.
pub fn set_on(rect: [i32; 4], path: &str) -> bool {
    // SAFETY: as in `before`.
    unsafe {
        let Ok(d) = desktop() else { return false };
        for i in 0..d.GetMonitorDevicePathCount().unwrap_or(0) {
            let Ok(m) = d.GetMonitorDevicePathAt(i) else { continue };
            let id = take(m);
            let r = d.GetMonitorRECT(&HSTRING::from(id.as_str())).unwrap_or_default();
            if [r.left, r.top, r.right - r.left, r.bottom - r.top] == rect {
                let _ = d.SetPosition(DWPOS_FILL);
                return d.SetWallpaper(&HSTRING::from(id.as_str()), &HSTRING::from(path)).is_ok();
            }
        }
        false
    }
}

/// Bring back what `before` saw. A slideshow comes back with its folder; Spotlight cannot be switched on from
/// outside, so its last picture stays until the user picks Spotlight again.
pub fn restore(b: &smooth_core::live::Before) -> bool {
    use windows::Win32::Foundation::COLORREF;
    // SAFETY: as in `before`.
    unsafe {
        let Ok(d) = desktop() else { return false };
        let _ = d.SetBackgroundColor(COLORREF(b.colour));
        if b.kind == 2 {
            if let Some(folder) = b.slideshow.first() {
                let item: Result<IShellItem> = SHCreateItemFromParsingName(&HSTRING::from(folder.as_str()), None);
                if let Ok(arr) = item.and_then(|i| SHCreateShellItemArrayFromShellItem::<_, IShellItemArray>(&i)) {
                    if d.SetSlideshow(&arr).is_ok() {
                        return true;
                    }
                }
            }
        }
        let _ = d.SetPosition(DESKTOP_WALLPAPER_POSITION(b.position));
        let mut ok = true;
        for (id, path) in &b.pictures {
            if !path.is_empty() && std::path::Path::new(path).is_file() {
                ok &= d.SetWallpaper(&HSTRING::from(id.as_str()), &HSTRING::from(path.as_str())).is_ok();
            }
        }
        if b.pictures.values().all(|p| p.is_empty()) {
            // A plain colour: no picture at all.
            ok &= d.SetWallpaper(PCWSTR::null(), w!("")).is_ok();
        }
        ok
    }
}
